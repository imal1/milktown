//! External image tools receive only the selected files. Custom arguments are
//! tokenized without a shell, before substituting document-controlled strings.
use super::*;
use std::collections::HashMap;

enum Uploader {
    Cli(Process),
    Server(u16),
    IPic,
}

impl Uploader {
    fn configured(prefs: &Prefs, document: Option<&Path>) -> Result<Self, String> {
        let service = prefs.get("imageService");
        if service == "iPic" {
            return Ok(Self::IPic);
        }
        if matches!(service, "PicGo" | "PicList") {
            return prefs
                .get("imagePort")
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .map(Self::Server)
                .ok_or_else(|| prefs.tr("Invalid port", "端口无效").to_string());
        }
        let configured = prefs.get("uploader").trim();
        let default = match service {
            "uPic" => "/Applications/uPic.app/Contents/MacOS/uPic",
            "Picsee" => "/Applications/Picsee.app/Contents/MacOS/Picsee",
            "PicGo-Core" => "/opt/homebrew/bin/picgo",
            "Upgit" => "/opt/homebrew/bin/upgit",
            _ => "",
        };
        let configured = if configured.is_empty() {
            default
        } else {
            configured
        };
        let mut parts = if Path::new(configured).is_file() {
            vec![configured.to_owned()]
        } else {
            shlex::split(configured).unwrap_or_default()
        };
        if !parts.first().is_some_and(|s| Path::new(s).is_absolute()) {
            return Err(prefs
                .tr(
                    "Set an upload program in Preferences → Image",
                    "请在偏好设置的图像面板中配置上传程序",
                )
                .into());
        }
        let mut process = Process::new(parts.remove(0));
        match service {
            "uPic" => {
                process.args(["-o", "url", "-u"]);
            }
            "Picsee" => {
                process.arg("-u");
            }
            "PicGo-Core" => {
                process.arg("upload");
            }
            _ => {}
        }
        let path = document.and_then(Path::to_str).unwrap_or_default();
        let name = document
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let args = prefs.get("uploaderArgs").replace("\\n", "\n");
        for arg in parts
            .iter()
            .map(String::as_str)
            .chain(args.split(['\n', '\t']).filter(|v| !v.is_empty()))
        {
            // Do not interpret any placeholders contained inside the filename.
            let mut expanded = String::new();
            for (i, piece) in arg.split("${filepath}").enumerate() {
                if i != 0 {
                    expanded.push_str(path);
                }
                expanded.push_str(&piece.replace("${filename}", name));
            }
            process.arg(expanded);
        }
        Ok(Self::Cli(process))
    }

    fn run(self, files: &[PathBuf]) -> Result<Vec<String>, String> {
        match self {
            Self::Cli(mut cmd) => {
                cmd.args(files);
                let output = execute_upload(&mut cmd, None)?;
                let mut links: Vec<_> = output
                    .trim_end()
                    .lines()
                    .rev()
                    .take(files.len())
                    .map(|s| s.trim().to_string())
                    .collect();
                links.reverse();
                Ok(links)
            }
            Self::Server(port) => {
                // The two Mac apps expose the same loopback API. Ignore curl
                // configuration, proxy settings, and redirects away from it.
                let mut cmd = Process::new("/usr/bin/curl");
                cmd.args([
                    "--disable",
                    "--silent",
                    "--show-error",
                    "--fail",
                    "--noproxy",
                    "*",
                    "--connect-timeout",
                    "3",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "4194304",
                    "--header",
                    "Content-Type: application/json",
                    "--data-binary",
                    "@-",
                ])
                .arg(format!("http://127.0.0.1:{port}/upload"));
                let result = execute_upload(&mut cmd, Some(json!({"list":files}).to_string()))?;
                let answer: Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
                if answer["success"] != true {
                    return Err(answer["message"]
                        .as_str()
                        .unwrap_or("Upload failed")
                        .chars()
                        .take(300)
                        .collect());
                }
                serde_json::from_value(answer["result"].clone()).map_err(|e| e.to_string())
            }
            Self::IPic => Err("iPic must use the AppKit pasteboard".into()),
        }
    }
}

fn validate(links: Vec<String>, expected: usize) -> Result<Vec<String>, String> {
    if links.len() != expected {
        return Err(format!(
            "Expected {expected} URLs, received {}",
            links.len()
        ));
    }
    links
        .into_iter()
        .map(|s| {
            if let Ok(link) = url::Url::parse(&s)
                && matches!(link.scheme(), "https" | "http")
                && link.has_host()
                && link.username().is_empty()
                && link.password().is_none()
                && !s.chars().any(char::is_control)
            {
                Ok(link.into())
            } else {
                Err("Uploader did not return a valid HTTP(S) URL".into())
            }
        })
        .collect()
}

pub(super) struct UploadFolder(pub(super) PathBuf);
impl UploadFolder {
    pub(super) fn create() -> Result<Self, String> {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!(
            "milktown-upload-{}-{}",
            std::process::id(),
            storage::now()
        ));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
    fn images(&self) -> Result<Vec<PathBuf>, String> {
        let files: Vec<_> = ["Apple.png", "Sea Bird.png"]
            .into_iter()
            .map(|s| self.0.join(s))
            .collect();
        if mac::call("sample-images", json!({"paths":files})) != true {
            return Err("Could not generate test images".into());
        }
        Ok(files)
    }
}
impl Drop for UploadFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Editor {
    pub(in crate::editor) fn test_uploader(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.upload_images(None, w, cx);
    }
    pub(super) fn upload_images(
        &mut self,
        refs: Option<Vec<ImageRef>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.upload_files(refs, None, w, cx)
    }
    pub(super) fn upload_files(
        &mut self,
        refs: Option<Vec<ImageRef>>,
        staging: Option<UploadFolder>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = self.file.path.clone();
        let uploader = match Uploader::configured(&self.prefs, document.as_deref()) {
            Ok(u) => u,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        let mut sites = Vec::new();
        let mut files = Vec::new();
        let mut test_files = None;
        if let Some(refs) = refs {
            let mut index = HashMap::new();
            for image in refs {
                if let Some(path) = self.image_path(&image.url)
                    && path.is_file()
                    && Self::image_file(&path)
                {
                    let slot = *index.entry(storage::canonical(&path)).or_insert_with(|| {
                        files.push(path);
                        files.len() - 1
                    });
                    sites.push((image.pos, slot, image.html));
                }
            }
            if files.is_empty() {
                self.notify(self.tr("No local images found", "未找到本地图片"));
                return;
            }
        } else {
            match UploadFolder::create().and_then(|batch| Ok((batch.images()?, batch))) {
                Ok((images, batch)) => {
                    files = images;
                    test_files = Some(batch)
                }
                Err(e) => {
                    self.notify(e);
                    return;
                }
            }
        }
        let generation = self.doc.index.generation;
        let count = files.len();
        self.notify(self.tr("Uploading…", "正在上传…"));
        cx.spawn_in(w, async move |this, app| {
            // The uploader needs the temporary files until the last response.
            let _staging = staging;
            let result = if matches!(uploader, Uploader::IPic) {
                let id = mac::start(None, "ipic", json!({"paths":files}));
                loop {
                    if let Some(reply) = mac::take(id) {
                        break if let Some(error) = reply["error"].as_str() {
                            Err(error.to_string())
                        } else {
                            serde_json::from_value(reply["urls"].clone()).map_err(|e| e.to_string())
                        };
                    }
                    app.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    if this.upgrade().is_none() {
                        mac::forget(id);
                        return;
                    }
                }
            } else {
                app.background_executor()
                    .spawn(async move { uploader.run(&files) })
                    .await
            }
            .and_then(|links| validate(links, count));
            let _ = this.update_in(app, |ui, w, cx| {
                match result {
                    Ok(links) if test_files.is_some() => ui.prompt(
                        "info",
                        ui.tr("Upload successful", "上传成功"),
                        &links.join("\n"),
                        &[],
                        ui.tr("OK", "好"),
                        "",
                    ),
                    Ok(links)
                        if !ui.doc.readonly
                            && ui.doc.marked.is_none()
                            && ui.doc.index.generation == generation
                            && ui.file.path == document =>
                    {
                        let changes = sites
                            .into_iter()
                            .map(|(range, slot, html)| {
                                let url = &links[slot];
                                let src = if html {
                                    export::escape(url)
                                } else {
                                    url.replace('(', "%28").replace(')', "%29")
                                };
                                (range, src)
                            })
                            .collect();
                        ui.replace_images(changes, w, cx);
                        ui.notify(ui.tr("Upload successful", "上传成功"))
                    }
                    Ok(_) => {
                        ui.notify(ui.tr("Document changed during upload", "上传期间文档已修改"))
                    }
                    Err(error) if test_files.is_some() => ui.prompt(
                        "info",
                        ui.tr("Upload failed", "上传失败"),
                        &error,
                        &[],
                        ui.tr("OK", "好"),
                        "",
                    ),
                    Err(error) => ui.notify(error),
                };
                cx.notify()
            });
        })
        .detach();
    }
}

// Keep GPUI responsive even if a command produces diagnostics before reading
// stdin, never reads at all, or leaves a child holding one of the pipes open.
fn execute_upload(cmd: &mut Process, input: Option<String>) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::sync::mpsc;
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(|e| format!("{}  {e}", cmd.get_program().to_string_lossy()))?;
    let (tx, rx) = mpsc::channel();
    for (stdout, pipe) in [
        (
            true,
            Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
        ),
        (false, Box::new(child.stderr.take().unwrap())),
    ] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = pipe.take(LIMIT + 1).read_to_end(&mut bytes).map(|_| bytes);
            let _ = tx.send((stdout, result));
        });
    }
    drop(tx);
    if let (Some(input), Some(mut writer)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = writer.write_all(input.as_bytes());
        });
    }
    let mut out = Vec::new();
    let mut err = Vec::new();
    let end = Instant::now() + Duration::from_secs(120);
    let completed = (|| {
        for _ in 0..2 {
            let (stdout, data) = rx
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .map_err(|_| "Upload timed out".to_string())?;
            let data = data.map_err(|e| e.to_string())?;
            if data.len() as u64 > LIMIT {
                return Err("Upload tool returned too much data".into());
            }
            if stdout { out = data } else { err = data }
        }
        while Instant::now() < end {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("Upload timed out".to_string())
    })();
    let status = completed.inspect_err(|_| {
        let _ = child.kill();
        let _ = child.wait();
    })?;
    if !status.success() {
        let message = String::from_utf8_lossy(&err);
        return Err(if message.trim().is_empty() {
            status.to_string()
        } else {
            message.chars().take(420).collect()
        });
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}
