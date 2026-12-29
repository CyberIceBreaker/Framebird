use super::{App, Tab, reverse::Input};
use egui::{Context, Ui};
use reqwest::{
    Url,
    blocking::{Client, multipart},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::{Com::*, Threading::GetCurrentThreadId},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, Result},
};

pub struct Apartment;
impl Apartment {
    pub fn init() -> Option<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .ok()
                .map(|_| Self)
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) fn parent() -> Option<HWND> {
    unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> BOOL {
        let mut title = [0u16; 32];
        let n = unsafe { GetWindowTextW(hwnd, &mut title) };
        if String::from_utf16_lossy(&title[..n as usize]) == "Framebird" {
            unsafe {
                *(param.0 as *mut HWND) = hwnd;
            }
            return false.into();
        }
        true.into()
    }
    let mut hwnd = HWND::default();
    // Enumeration is synchronous and limited to this UI thread.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(find),
            LPARAM(&mut hwnd as *mut HWND as isize),
        );
    }
    (!hwnd.0.is_null()).then_some(hwnd)
}

struct Session {
    controller: RefCell<Option<ICoreWebView2Controller>>,
    close: Cell<bool>,
    error: Cell<bool>,
    loading: Cell<bool>,
    inspecting: Cell<bool>,
    verification: Cell<bool>,
    matches: RefCell<Option<Vec<super::Post>>>,
    epoch: Cell<u64>,
    ctx: Context,
    profile: std::path::PathBuf,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(controller) = self.controller.get_mut().take() {
            unsafe {
                let _ = controller.Close();
            }
        }
    }
}
fn allowed(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.domain().is_some_and(|host| {
                ["yandex.com", "yandex.ru", "yandex.net"]
                    .iter()
                    .any(|h| host == *h || host.ends_with(&format!(".{h}")))
            })
    })
}
fn ready_matches(value: &serde_json::Value) -> Option<Vec<super::Post>> {
    if value["verify"] != false {
        return None;
    }
    let posts = super::reverse::yandex(value).ok()?;
    (!posts.is_empty() || value["empty"] == true).then_some(posts)
}
impl Session {
    fn inspect(self: &Rc<Self>) {
        let Some(c) = self.controller.borrow().clone() else {
            return;
        };
        if self.inspecting.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        let epoch = self.epoch.get();
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
            if let Some(s) = weak.upgrade() {
                s.inspecting.set(false);
                if hr.is_ok()
                    && epoch == s.epoch.get()
                    && data.len() < 512 * 1024
                    && let Ok(value) = serde_json::from_str::<serde_json::Value>(&data)
                    && let Some(verify) = value["verify"].as_bool()
                {
                    s.verification.set(verify);
                    s.matches.replace(ready_matches(&value));
                    s.ctx.request_repaint();
                }
            }
            Ok(())
        }));
        let script = HSTRING::from(include_str!("yandex_matches.js"));
        if unsafe {
            c.CoreWebView2()
                .and_then(|core| core.ExecuteScript(&script, &done))
        }
        .is_err()
        {
            self.inspecting.set(false);
        }
    }
    fn start(self: &Rc<Self>, hwnd: HWND, url: Url) -> Result<()> {
        let weak = Rc::downgrade(self);
        let ready =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let Some(session) = weak.upgrade() else {
                    return Ok(());
                };
                let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    move |hr, controller| {
                        if let Some(s) = weak.upgrade() {
                            let result = hr.and_then(|_| {
                                s.attach(controller.ok_or_else(windows::core::Error::empty)?, &url)
                            });
                            s.error.set(result.is_err());
                            s.ctx.request_repaint();
                        } else if let Some(c) = controller {
                            unsafe {
                                let _ = c.Close();
                            }
                        }
                        Ok(())
                    },
                ));
                if hr
                    .and_then(|_| unsafe {
                        env.ok_or_else(windows::core::Error::empty)?
                            .CreateCoreWebView2Controller(hwnd, &handler)
                    })
                    .is_err()
                {
                    session.error.set(true);
                    session.ctx.request_repaint();
                }
                Ok(())
            }));
        let path = HSTRING::from(self.profile.as_os_str());
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &ready) }
    }
    fn attach(self: &Rc<Self>, controller: ICoreWebView2Controller, url: &Url) -> Result<()> {
        unsafe {
            controller.SetIsVisible(false)?;
            controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: 1100,
                bottom: 800,
            })?;
            let core = controller.CoreWebView2()?;
            let weak = Rc::downgrade(self);
            let mut token = 0;
            controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
                    if let Some(args) = args {
                        let mut key = 0;
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        args.VirtualKey(&mut key)?;
                        args.KeyEventKind(&mut kind)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            && key == u32::from(b'W')
                            && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                            && let Some(s) = weak.upgrade()
                        {
                            args.SetHandled(true)?;
                            s.close.set(true);
                            s.ctx.request_repaint();
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.controller.replace(Some(controller));
            core.Settings()?.SetAreHostObjectsAllowed(false)?;
            core.Settings()?.SetIsWebMessageEnabled(false)?;
            let mut token = 0;
            let navigation = Rc::downgrade(self);
            core.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        args.SetCancel(!allowed(&uri))?;
                        if allowed(&uri)
                            && let Some(s) = navigation.upgrade()
                        {
                            s.epoch.set(s.epoch.get().wrapping_add(1));
                            s.matches.borrow_mut().take();
                            s.verification
                                .set(uri.split('?').next().unwrap_or("").contains("captcha"));
                            s.ctx.request_repaint();
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            core.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|sender, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        let mut user = BOOL::default();
                        args.IsUserInitiated(&mut user)?;
                        if user.as_bool()
                            && let Some(core) = sender
                            && allowed(&uri)
                        {
                            core.Navigate(&HSTRING::from(uri))?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let weak = Rc::downgrade(self);
            core.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                    if let Some(s) = weak.upgrade() {
                        s.loading.set(false);
                        s.ctx.request_repaint();
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            core.Navigate(&HSTRING::from(url.as_str()))
        }
    }
}

fn upload_url(jpeg: Vec<u8>) -> anyhow::Result<Url> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()?;
    let form = multipart::Form::new().part(
        "upfile",
        multipart::Part::bytes(jpeg)
            .file_name("image.jpg")
            .mime_str("image/jpeg")?,
    );
    let response = client
        .post("https://yandex.com/images/touch/search")
        .query(&[
            ("rpt", "imageview"),
            ("format", "json"),
            (
                "request",
                r#"{"blocks":[{"block":"cbir-uploader__get-cbir-id"}]}"#,
            ),
        ])
        .multipart(form)
        .send()?
        .error_for_status()?;
    let data: serde_json::Value = serde_json::from_reader(std::io::Read::take(response, 1 << 20))?;
    let params = &data["blocks"][0]["params"];
    let id = params["cbirId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Upload unavailable"))?;
    let mut url = Url::parse("https://yandex.com/images/search")?;
    url.query_pairs_mut()
        .append_pair("cbir_id", id)
        .append_pair("rpt", "imageview")
        .append_pair("tabInt", "1");
    if let Some(original) = params["originalImageUrl"].as_str() {
        url.query_pairs_mut().append_pair("url", original);
    }
    Ok(url)
}

pub struct Browser {
    session: Option<Rc<Session>>,
    pending: Option<std::sync::mpsc::Receiver<Option<Url>>>,
    bounds: Option<RECT>,
    shown: Option<RECT>,
    manual: bool,
    profile: std::path::PathBuf,
    started: std::time::Instant,
    next_check: std::time::Instant,
    expanded: bool,
}
impl Browser {
    pub fn upload(input: Input, c: Client, ctx: &Context, profile: std::path::PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let url = input.jpeg(&c).and_then(upload_url).ok();
            if tx.send(url).is_ok() {
                ctx.request_repaint();
            }
        });
        Self {
            pending: Some(rx),
            session: None,
            bounds: None,
            shown: None,
            manual: false,
            profile,
            started: std::time::Instant::now(),
            next_check: std::time::Instant::now(),
            expanded: false,
        }
    }
    pub fn new(url: Url, ctx: &Context, profile: std::path::PathBuf) -> Self {
        let session = parent().and_then(|hwnd| {
            std::fs::create_dir_all(&profile).ok()?;
            let s = Rc::new(Session {
                controller: Default::default(),
                loading: Cell::new(true),
                close: Cell::new(false),
                error: Cell::new(false),
                ctx: ctx.clone(),
                profile: profile.clone(),
                inspecting: Cell::new(false),
                verification: Cell::new(false),
                matches: Default::default(),
                epoch: Cell::new(0),
            });
            s.start(hwnd, url).ok()?;
            Some(s)
        });
        Self {
            session,
            pending: None,
            bounds: None,
            shown: None,
            manual: false,
            profile,
            started: std::time::Instant::now(),
            next_check: std::time::Instant::now(),
            expanded: false,
        }
    }
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        if let Some(rx) = &self.pending
            && let Ok(result) = rx.try_recv()
        {
            let manual = result.is_none();
            *self = Self::new(
                result.unwrap_or_else(|| Url::parse("https://yandex.com/images/").unwrap()),
                ui.ctx(),
                self.profile.clone(),
            );
            self.manual = manual;
        }
        if self.session.as_ref().is_some_and(|s| s.close.get()) {
            return true;
        }
        let mut close = false;
        let elapsed = self.started.elapsed();
        let s = self.session.as_ref();
        let verify = s.is_some_and(|s| s.verification.get());
        let waiting = self.pending.is_some();
        let available = s.is_some_and(|s| !s.error.get());
        if let Some(s) = s.filter(|_| available) {
            let now = std::time::Instant::now();
            if now >= self.next_check {
                s.inspect();
                self.next_check = now
                    + Duration::from_millis(if verify || elapsed.as_secs() > 20 {
                        1500
                    } else {
                        650
                    });
            }
            ui.ctx()
                .request_repaint_after(self.next_check.saturating_duration_since(now));
        }
        ui.horizontal_wrapped(|ui| {
            if waiting {
                ui.spinner();
                ui.label("Preparing image…");
            } else if !available {
                ui.hyperlink_to(
                    "Check your WebView2 installation",
                    "https://developer.microsoft.com/microsoft-edge/webview2/",
                );
            } else if verify {
                ui.strong("Complete Yandex verification to continue");
            } else if self.manual {
                ui.label("Upload failed. Select the image using the camera below.");
            } else {
                if elapsed.as_secs() < 20 {
                    ui.spinner();
                    ui.label("Finding visual matches…");
                } else {
                    ui.label(
                        "Still waiting for matches. Check the Yandex page or try another image.",
                    );
                }
                if ui
                    .selectable_label(self.expanded, "Show Yandex page")
                    .clicked()
                {
                    self.expanded = !self.expanded;
                }
            }
            close = ui.button("Cancel").clicked();
        });
        ui.separator();
        if !(available && (verify || self.manual || self.expanded || elapsed.as_secs() >= 20)) {
            return close;
        }
        let r = ui.available_rect_before_wrap();
        let p = ui.ctx().pixels_per_point();
        self.bounds = r.is_positive().then(|| RECT {
            left: (r.left() * p).round() as i32,
            top: (r.top() * p).round() as i32,
            right: (r.right() * p).round() as i32,
            bottom: (r.bottom() * p).round() as i32,
        });
        close
    }
    pub fn take_matches(&self) -> Option<Vec<super::Post>> {
        self.session.as_ref()?.matches.borrow_mut().take()
    }
    pub fn present(&mut self, active: bool) {
        let target = self.bounds.take().filter(|_| active);
        if target == self.shown {
            return;
        }
        if let Some(s) = &self.session
            && let Some(c) = s.controller.borrow().as_ref()
        {
            unsafe {
                if let Some(r) = target {
                    let _ = c.SetBounds(r);
                }
                let _ = c.SetIsVisible(target.is_some());
            }
            self.shown = target;
        }
    }
}
impl App {
    pub fn open_yandex(&mut self, web: Browser, input: Input) {
        self.generation += 1;
        self.tab = self.tabs.len();
        self.tabs.push(Tab {
            term: "Yandex Images matches".into(),
            generation: self.generation,
            page: 1,
            pending: 1,
            reverse: Some(super::reverse::Results {
                engine: super::reverse::Engine::YandexWeb,
                input,
                error: None,
            }),
            gallery_tab: true,
            web: Some(web),
            ..Default::default()
        });
        self.status = "Yandex Images".into();
        self.view = 0;
        self.focus_search = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_results_and_leaves_verification_to_the_user() {
        use serde_json::json;
        let row = json!({"url":"https://example.org/image.jpg"});
        assert!(ready_matches(&json!({"verify":true,"images":[row]})).is_none());
        assert!(ready_matches(&json!({"verify":false,"images":[]})).is_none());
        assert!(
            ready_matches(&json!({"verify":false,"images":[],"empty":true}))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            ready_matches(&json!({"verify":false,"images":[row,row]}))
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn scoped_navigation() {
        assert!(allowed("https://yandex.com/images/search"));
        assert!(allowed("https://www.yandex.ru/showcaptcha"));
        for url in [
            "https://yandex.com.example.org",
            "https://evilyandex.com",
            "file:///C:/",
            "http://yandex.com",
            "https://yandex.com@evil.com",
        ] {
            assert!(!allowed(url));
        }
    }
    #[test]
    #[ignore = "Requires desktop WebView2 runtime and public internet"]
    fn close_releases_browser() {
        use windows::{Win32::System::Threading::*, core::w};
        fn pump_until(mut check: impl FnMut() -> bool) {
            let start = std::time::Instant::now();
            while !check() {
                assert!(start.elapsed() < Duration::from_secs(60));
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let _sta = Apartment::init().unwrap();
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Framebird"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                1000,
                750,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let ctx = Context::default();
        let home = tempfile::tempdir().unwrap();
        let mut app = App::with_profile(&ctx, home.path()).unwrap();
        let path = home.path().join("demo.jpg");
        let bytes = app
            .c
            .get("https://images.plurk.com/32B15UXxymfSMwKGTObY5e.jpg")
            .send()
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .unwrap();
        std::fs::write(&path, bytes).unwrap();
        let url = upload_url(Input::File(path).jpeg(&app.c).unwrap()).unwrap();
        app.open_yandex(
            Browser::new(url, &ctx, app.yandex_profile.clone()),
            Input::File("demo.jpg".into()),
        );
        let web = app.tabs[app.tab].web.as_mut().unwrap();
        let s = web.session.as_ref().unwrap();
        let path = s.profile.clone();
        pump_until(|| {
            assert!(!s.error.get());
            s.controller.borrow().is_some()
        });
        let mut pid = 0;
        unsafe {
            let core = s
                .controller
                .borrow()
                .as_ref()
                .unwrap()
                .CoreWebView2()
                .unwrap();
            core.BrowserProcessId(&mut pid).unwrap();
            let mut title = PWSTR::null();
            core.DocumentTitle(&mut title).unwrap();
            println!(
                "pid={pid}, title={}, path={}",
                take_pwstr(title),
                path.display()
            );
        }
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid).unwrap() };
        pump_until(|| {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100., 700.),
                    )),
                    ..Default::default()
                },
                |ui| app.update(ui),
            );
            app.tabs[app.tab].web.is_none()
        });
        let tab = &app.tabs[app.tab];
        println!("{} native results", tab.posts.len());
        assert!(!tab.posts.is_empty());
        assert!(
            tab.posts
                .iter()
                .all(|p| p.thumb.starts_with("https://") && !p.downloadable())
        );
        let start = std::time::Instant::now();
        pump_until(|| unsafe { WaitForSingleObject(handle, 0).0 == 0 });
        println!("browser exited after {:?}", start.elapsed());
        assert!(path.is_dir());
        let count = tab
            .posts
            .iter()
            .take(4)
            .filter(|post| {
                let Ok(response) = app
                    .c
                    .get(&post.thumb)
                    .header("Referer", &post.link)
                    .timeout(Duration::from_secs(6))
                    .send()
                    .and_then(|r| r.error_for_status())
                else {
                    return false;
                };
                let mut bytes = Vec::new();
                use std::io::Read;
                response.take(4 << 20).read_to_end(&mut bytes).is_ok()
                    && crate::media::scaled(bytes, 256).is_ok()
            })
            .count();
        println!("{count} of first four previews decoded");
        assert!(count > 0);
        app.close_tab(app.tab);
        assert_eq!(app.tabs.len(), 1);
        unsafe {
            windows::Win32::Foundation::CloseHandle(handle).unwrap();
            DestroyWindow(hwnd).unwrap();
        }
    }
}
