use std::cell::RefCell;
use std::time::Instant;

use engine::{Engine, EngineConfig};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfDisplayAttributeProvider, ITfDocumentMgr,
    ITfKeyEventSink, ITfKeystrokeMgr, ITfSource, ITfTextInputProcessor_Impl,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfThreadFocusSink,
    ITfThreadFocusSink_Impl, ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
};
use windows_core::{IUnknown, IUnknownImpl, Interface, Ref, implement};

use super::composition::{Atoms, Work, register_atoms};
use super::keysink::insert_shown;
use super::register;
use super::sta::Sta;
use super::window::{CandidateWindow, List};
use super::{Live, failed};
use crate::config::{Config, Toggle};
use crate::guard::guard;
use crate::keys::{Options, ShiftTap, Step};
use crate::log;
use crate::paths::{Paths, RoamingPaths};

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    ITfDisplayAttributeProvider,
    Agile = false
)]
pub struct TextService {
    pub state: Sta<RefCell<State>>,
    _live: Live,
}

#[derive(Default)]
pub struct State {
    pub thread_mgr: Option<ITfThreadMgr>,
    pub client: u32,
    pub engine: Option<Engine>,
    pub toggle: Toggle,
    pub options: Options,
    pub on: bool,
    pub step: Step,
    pub shift_tap: ShiftTap,
    pub composition: Option<ITfComposition>,
    pub window: Option<CandidateWindow>,
    pub window_failed: bool,
    pub anchor: Option<(RECT, HWND)>,
    pub sink_cookies: Vec<u32>,
    pub atoms: Option<Atoms>,
}

impl TextService {
    pub fn new() -> TextService {
        TextService {
            state: Sta::new(RefCell::new(State::default())),
            _live: Live::new(),
        }
    }
}

impl TextService_Impl {
    fn activate(&self, thread_mgr: Option<&ITfThreadMgr>, client: u32) -> windows_core::Result<()> {
        if Paths::from_env().is_some_and(|p| p.is_disabled()) {
            log::info("activate: turned off by the safety switch");
            return Ok(());
        }
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.client = client;
        }
        // SAFETY: a plain query of this thread's keyboard layout.
        let layout = unsafe { GetKeyboardLayout(0) };
        log::info(&format!(
            "activate (version {}, client {client}, keyboard layout {:08X})",
            env!("CARGO_PKG_VERSION"),
            layout.0.addr()
        ));
        let Some(thread_mgr) = thread_mgr else {
            return Ok(());
        };
        let Some((engine, toggle, options)) = load() else {
            return Ok(());
        };
        let keystrokes: ITfKeystrokeMgr = thread_mgr.cast()?;
        let sink: ITfKeyEventSink = self.to_interface();
        // SAFETY: client is the id TSF gave this activation, and sink is a live interface.
        if let Err(err) = unsafe { keystrokes.AdviseKeyEventSink(client, &sink, true) } {
            log::error("advise the key sink", &err);
            return Err(err);
        }
        let sink_cookies = self.advise_focus_sinks(thread_mgr);
        let atoms = register_atoms();
        if let Ok(mut state) = self.state.try_borrow_mut() {
            *state = State {
                thread_mgr: Some(thread_mgr.clone()),
                client,
                engine: Some(engine),
                toggle,
                options,
                on: true,
                sink_cookies,
                atoms,
                ..State::default()
            };
        }
        Ok(())
    }

    fn advise_focus_sinks(&self, thread_mgr: &ITfThreadMgr) -> Vec<u32> {
        let source: ITfSource = match thread_mgr.cast() {
            Ok(source) => source,
            Err(err) => {
                log::error("advise the focus sinks", &err);
                return Vec::new();
            }
        };
        let unknown: IUnknown = self.to_interface();
        let mut cookies = Vec::new();
        for iid in [ITfThreadMgrEventSink::IID, ITfThreadFocusSink::IID] {
            // SAFETY: iid outlives the call, and unknown is this live object, which implements
            // the interface iid names.
            match unsafe { source.AdviseSink(&iid, &unknown) } {
                Ok(cookie) => cookies.push(cookie),
                Err(err) => log::error("advise a focus sink", &err),
            }
        }
        cookies
    }

    fn finish_word(&self, reason: &str) {
        let (composition, commit) = {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return;
            };
            let state = &mut *state;
            let Some(composition) = state.composition.clone() else {
                return;
            };
            let Some(engine) = state.engine.as_mut() else {
                return;
            };
            if let Some(window) = &state.window {
                window.hide();
            }
            (composition, insert_shown(engine, &mut state.step))
        };
        log::info(reason);
        // SAFETY: plain calls on a live composition and its range; the results are owned.
        let context = unsafe { composition.GetRange().and_then(|r| r.GetContext()) };
        match context {
            Ok(context) => self.request(
                &context,
                Work {
                    commit,
                    shown: String::new(),
                    converted: 0,
                },
                List::default(),
                false,
            ),
            Err(err) => log::error("finish the word", &err),
        }
    }

    fn focus_moved(&self, focus: Option<&ITfDocumentMgr>) {
        let Ok(composition) = self.state.try_borrow().map(|s| s.composition.clone()) else {
            return;
        };
        let Some(composition) = composition else {
            return;
        };
        // SAFETY: plain calls on a live composition, its range and its context; the results
        // are owned.
        let document = unsafe {
            composition
                .GetRange()
                .and_then(|r| r.GetContext())
                .and_then(|c| c.GetDocumentMgr())
        };
        if document.ok().as_ref() != focus {
            self.finish_word("focus moved to another document: word inserted");
        }
    }

    fn deactivate(&self) -> windows_core::Result<()> {
        let Ok(mut state) = self.state.try_borrow_mut() else {
            log::info("deactivate: busy");
            return Ok(());
        };
        let client = state.client;
        let thread_mgr = state.thread_mgr.take();
        let sink_cookies = std::mem::take(&mut state.sink_cookies);
        let composition = state.composition.clone();
        let shown = match state.engine.take() {
            Some(mut engine) => {
                let shown = insert_shown(&mut engine, &mut state.step);
                if let Some(err) = engine.user_error() {
                    log::error("user.tsv", err);
                }
                shown
            }
            None => String::new(),
        };
        state.on = false;
        state.anchor = None;
        let window = state.window.take();
        drop(state);
        drop(window);
        log::info(&format!("deactivate (client {client})"));

        if let Some(composition) = composition {
            // SAFETY: plain calls on a live composition and its range; the results are owned.
            let context = unsafe { composition.GetRange().and_then(|r| r.GetContext()) };
            match context {
                Ok(context) => self.request(
                    &context,
                    Work {
                        commit: shown,
                        shown: String::new(),
                        converted: 0,
                    },
                    List::default(),
                    false,
                ),
                Err(err) => log::error("end the composition", &err),
            }
        }
        if let Some(thread_mgr) = thread_mgr {
            if let Ok(source) = thread_mgr.cast::<ITfSource>() {
                for cookie in sink_cookies {
                    // SAFETY: cookie came from AdviseSink on this thread manager in activate.
                    if let Err(err) = unsafe { source.UnadviseSink(cookie) } {
                        log::error("unadvise a focus sink", &err);
                    }
                }
            }
            let keystrokes: ITfKeystrokeMgr = thread_mgr.cast()?;
            // SAFETY: client is the id the key sink was advised with.
            unsafe { keystrokes.UnadviseKeyEventSink(client) }?;
        }
        Ok(())
    }
}

fn load() -> Option<(Engine, Toggle, Options)> {
    let Some(roaming) = RoamingPaths::from_env() else {
        log::info("activate: APPDATA is not set, keys pass through");
        return None;
    };
    let config = match Config::load(&roaming.config()) {
        Ok(config) => config,
        Err(err) => {
            log::error("config.toml", &err);
            return None;
        }
    };
    let options = config.options();
    let Some(dict_path) = config.dictionary(register::installed_dictionary) else {
        log::info(
            "activate: no dictionary in config.toml or from the installer, keys pass through",
        );
        return None;
    };
    let start = Instant::now();
    let engine = match Engine::new(EngineConfig {
        spec_dir: dict_path.clone(),
        dict_path,
        user_path: roaming.user(),
    }) {
        Ok(engine) => engine,
        Err(err) => {
            log::error("load the dictionary", &err);
            return None;
        }
    };
    log::info(&format!(
        "dictionary loaded: {} words in {} ms",
        engine.dictionary_len(),
        start.elapsed().as_millis()
    ));
    if let Some(err) = engine.user_error() {
        log::error("user.tsv", err);
    }
    Some((engine, config.toggle, options))
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> windows_core::Result<()> {
        guard("Activate", failed, || self.activate(ptim.as_ref(), tid))
    }

    fn Deactivate(&self) -> windows_core::Result<()> {
        guard("Deactivate", failed, || self.deactivate())
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnSetFocus(
        &self,
        pdimfocus: Ref<ITfDocumentMgr>,
        _pdimprevfocus: Ref<ITfDocumentMgr>,
    ) -> windows_core::Result<()> {
        guard("OnSetFocus", failed, || {
            self.focus_moved(pdimfocus.as_ref());
            Ok(())
        })
    }

    fn OnPushContext(&self, _pic: Ref<ITfContext>) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _pic: Ref<ITfContext>) -> windows_core::Result<()> {
        Ok(())
    }
}

impl ITfThreadFocusSink_Impl for TextService_Impl {
    fn OnSetThreadFocus(&self) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnKillThreadFocus(&self) -> windows_core::Result<()> {
        guard("OnKillThreadFocus", failed, || {
            self.finish_word("focus left the app: word inserted");
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(
        &self,
        ptim: Ref<ITfThreadMgr>,
        tid: u32,
        _dwflags: u32,
    ) -> windows_core::Result<()> {
        guard("ActivateEx", failed, || self.activate(ptim.as_ref(), tid))
    }
}
