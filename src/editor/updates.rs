use super::*;
use crate::update::{self, PreparedUpdate, ReleaseInfo};
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum UpdateStage {
    #[default]
    Idle,
    Checking,
    FetchingChecksums,
    Downloading,
    Verifying,
}

#[derive(Default)]
pub(super) struct UpdateFlow {
    stage: UpdateStage,
    manual: bool,
    auto_at: Option<Instant>,
    release: Option<ReleaseInfo>,
    stage_dir: Option<PathBuf>,
    prepared: Option<PreparedUpdate>,
    prepare_rx: Option<mpsc::Receiver<Result<PreparedUpdate, String>>>,
}

impl UpdateFlow {
    pub(super) fn schedule_auto(&mut self) {
        self.auto_at = Some(Instant::now() + Duration::from_secs(3));
    }
    pub(super) fn cleanup(&mut self, jobs: &mut Vec<Job>) {
        self.auto_at = None;
        self.stage = UpdateStage::Idle;
        self.prepare_rx = None;
        if let Some(prepared) = self.prepared.take() {
            prepared.cleanup();
        }
        if let Some(dir) = self.stage_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
        jobs.retain(|job| {
            if job.action.starts_with("update-") {
                mac::forget(job.id);
                false
            } else {
                true
            }
        });
    }
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1_000.0)
    } else {
        String::new()
    }
}

impl Editor {
    pub fn active_dialog(&self) -> Option<(&str, &str)> {
        self.overlay
            .dialog
            .as_ref()
            .map(|d| (d.id.as_str(), d.title.as_str()))
    }

    pub(super) fn start_update_check(&mut self, manual: bool, w: &Window) {
        if self.updates.stage != UpdateStage::Idle {
            if manual {
                let message = match self.updates.stage {
                    UpdateStage::Checking => self.tr("Checking for updates…", "正在检查更新…"),
                    UpdateStage::FetchingChecksums | UpdateStage::Downloading => {
                        self.tr("Downloading update…", "正在下载更新…")
                    }
                    UpdateStage::Verifying => self.tr("Verifying update…", "正在校验更新包…"),
                    UpdateStage::Idle => "",
                };
                if !message.is_empty() {
                    self.notify(message);
                }
            }
            return;
        }
        if manual && let Some(prepared) = self.updates.prepared.as_ref() {
            let version = prepared.version.clone();
            self.prompt_update_ready(&version);
            return;
        }
        let url = update::release_api_url();
        self.updates.stage = UpdateStage::Checking;
        self.updates.manual = manual;
        if manual {
            self.notify(self.tr("Checking for updates…", "正在检查更新…"));
        }
        self.spawn_job(
            w,
            "update-check",
            "http-get",
            json!({
                "url": url,
                "httpsOnly": update::https_only(&url),
                "userAgent": update::user_agent(),
                "accept": "application/vnd.github+json",
            }),
        );
    }

    pub(super) fn poll_updates(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.updates.auto_at
            && Instant::now() >= at
        {
            self.updates.auto_at = None;
            if self.prefs.on("autoUpdate")
                && self.updates.stage == UpdateStage::Idle
                && self.overlay.dialog.is_none()
            {
                self.start_update_check(false, w);
            }
        }
        let result = self
            .updates
            .prepare_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some(result) = result {
            self.updates.prepare_rx = None;
            self.updates.stage = UpdateStage::Idle;
            self.notice = None;
            match result {
                Ok(prepared) => {
                    let version = prepared.version.clone();
                    self.updates.prepared = Some(prepared);
                    self.prompt_update_ready(&version);
                }
                Err(error) => {
                    self.fail_update(&error, true);
                }
            }
            cx.notify();
        }
    }

    pub(super) fn finish_update_job(
        &mut self,
        job: Job,
        value: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if value["cancel"].as_bool() == Some(true) {
            self.reset_update_stage();
            return;
        }
        if let Some(err) = value["error"].as_str() {
            let show = self.updates.manual || job.action != "update-check";
            self.reset_update_stage();
            if show {
                self.fail_update(err, job.action != "update-check");
            }
            return;
        }
        match job.action.as_str() {
            "update-check" => {
                self.updates.stage = UpdateStage::Idle;
                let api = update::release_api_url();
                let require_https = update::https_only(&api);
                let Some(body) = value["text"].as_str() else {
                    if self.updates.manual {
                        self.fail_update(
                            self.tr("Empty response from GitHub.", "GitHub 返回了空响应。"),
                            false,
                        );
                    }
                    return;
                };
                let info = match update::parse_release(body, require_https) {
                    Ok(info) => info,
                    Err(err) => {
                        if self.updates.manual {
                            self.fail_update(&err, false);
                        }
                        return;
                    }
                };
                if !update::is_newer(&info.tag, update::CURRENT_VERSION) {
                    if self.updates.manual {
                        self.notice = None;
                        let body = if self.prefs.zh() {
                            format!("Milktown v{} 已是最新版本。", update::CURRENT_VERSION)
                        } else {
                            format!(
                                "Milktown v{} is the newest version available.",
                                update::CURRENT_VERSION
                            )
                        };
                        self.prompt(
                            "info",
                            self.tr("You're Up to Date", "已是最新版本"),
                            &body,
                            &[],
                            self.tr("OK", "好"),
                            "",
                        );
                    }
                    return;
                }
                self.notice = None;
                let size = format_size(info.asset_size);
                let header = if self.prefs.zh() {
                    if size.is_empty() {
                        format!(
                            "当前版本 v{} → 最新版本 {}",
                            update::CURRENT_VERSION,
                            info.tag
                        )
                    } else {
                        format!(
                            "当前版本 v{} → 最新版本 {}（{}）",
                            update::CURRENT_VERSION,
                            info.tag,
                            size
                        )
                    }
                } else if size.is_empty() {
                    format!("Version v{} → {}", update::CURRENT_VERSION, info.tag)
                } else {
                    format!(
                        "Version v{} → {} ({})",
                        update::CURRENT_VERSION,
                        info.tag,
                        size
                    )
                };
                let body = if info.summary.is_empty() {
                    header
                } else {
                    format!("{header}\n{}", info.summary)
                };
                let title = if self.prefs.zh() {
                    format!("发现新版本 {}", info.tag)
                } else {
                    format!("Update Available ({})", info.tag)
                };
                self.updates.release = Some(info);
                self.prompt(
                    "update-available",
                    &title,
                    &body,
                    &[],
                    self.tr("Update", "下载更新"),
                    self.tr("Release Page", "查看发布页"),
                );
            }
            "update-checksums" => {
                let Some(text) = value["text"].as_str() else {
                    self.reset_update_stage();
                    self.fail_update(
                        self.tr(
                            "Could not read SHA256SUMS.txt.",
                            "无法读取 SHA256SUMS.txt。",
                        ),
                        true,
                    );
                    return;
                };
                let Some(hash) = update::parse_sha256sums(text, update::ASSET_NAME) else {
                    self.reset_update_stage();
                    self.fail_update(
                        self.tr(
                            "SHA-256 entry for Milktown-arm64.zip not found.",
                            "未在校验文件中找到 Milktown-arm64.zip 的 SHA-256。",
                        ),
                        true,
                    );
                    return;
                };
                if let Some(info) = self.updates.release.as_mut() {
                    info.asset_sha256 = Some(hash);
                }
                self.start_update_download(w);
            }
            "update-download" => {
                let Some(zip_path) = value["path"].as_str().map(PathBuf::from) else {
                    self.reset_update_stage();
                    self.fail_update(
                        self.tr("Download produced no file.", "下载未生成安装包文件。"),
                        true,
                    );
                    return;
                };
                let Some(stage_dir) = self.updates.stage_dir.take() else {
                    self.reset_update_stage();
                    return;
                };
                let Some(info) = self.updates.release.as_ref() else {
                    let _ = std::fs::remove_dir_all(stage_dir);
                    self.reset_update_stage();
                    return;
                };
                let Some(expected) = info.asset_sha256.clone() else {
                    let _ = std::fs::remove_dir_all(stage_dir);
                    self.reset_update_stage();
                    self.fail_update(
                        self.tr(
                            "Release is missing SHA-256 checksum.",
                            "发布缺少 SHA-256 校验信息。",
                        ),
                        true,
                    );
                    return;
                };
                let Some(target_app) = update::current_app_bundle() else {
                    let _ = std::fs::remove_dir_all(stage_dir);
                    self.reset_update_stage();
                    self.prompt_manual_update();
                    return;
                };
                let version = info.tag.clone();
                self.updates.stage = UpdateStage::Verifying;
                self.notify(self.tr("Verifying update…", "正在校验更新包…"));
                let (tx, rx) = mpsc::channel();
                self.updates.prepare_rx = Some(rx);
                std::thread::spawn(move || {
                    let result = update::prepare_install(
                        stage_dir.clone(),
                        &zip_path,
                        &expected,
                        &version,
                        target_app,
                    );
                    if result.is_err() {
                        let _ = std::fs::remove_dir_all(stage_dir);
                    }
                    let _ = tx.send(result);
                });
                cx.notify();
            }
            _ => (),
        }
    }

    fn reset_update_stage(&mut self) {
        self.updates.stage = UpdateStage::Idle;
        self.updates.prepare_rx = None;
        if let Some(dir) = self.updates.stage_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn fail_update(&mut self, reason: &str, offer_release_page: bool) {
        self.notice = None;
        let has_url = offer_release_page && self.updates.release.is_some();
        if has_url {
            self.prompt(
                "update-failed",
                self.tr("Update Failed", "更新失败"),
                reason,
                &[],
                self.tr("Open Page", "打开发布页"),
                "",
            );
        } else {
            self.prompt(
                "info",
                self.tr("Update Check Failed", "检查更新失败"),
                reason,
                &[],
                self.tr("OK", "好"),
                "",
            );
        }
    }

    fn prompt_manual_update(&mut self) {
        self.notice = None;
        self.prompt(
            "update-manual",
            self.tr("Manual Update Required", "需手动更新"),
            self.tr(
                "This Milktown installation cannot be replaced in place.\nOpen the GitHub release page to download and install manually.",
                "当前运行位置不可写或未从 Milktown.app 启动。\n请前往 GitHub 发布页下载安装包手动替换。",
            ),
            &[],
            self.tr("Open Page", "打开发布页"),
            "",
        );
    }

    fn prompt_update_ready(&mut self, version: &str) {
        self.notice = None;
        let title = if self.prefs.zh() {
            format!("更新已就绪（{version}）")
        } else {
            format!("Update Ready ({version})")
        };
        let body = if self.prefs.zh() {
            format!(
                "已下载并校验 Milktown {version}。\n点击「立即重启」将保存会话、替换应用并重新启动。"
            )
        } else {
            format!(
                "Milktown {version} has been downloaded and verified.\nClick Restart to replace the app and relaunch."
            )
        };
        self.prompt(
            "update-ready",
            &title,
            &body,
            &[],
            self.tr("Restart", "立即重启"),
            "",
        );
    }

    fn start_update_download(&mut self, w: &Window) {
        let Some(info) = self.updates.release.as_ref() else {
            self.reset_update_stage();
            return;
        };
        let stage_dir = match update::create_stage_dir() {
            Ok(dir) => dir,
            Err(err) => {
                self.reset_update_stage();
                self.fail_update(&err.to_string(), true);
                return;
            }
        };
        let zip_path = stage_dir.join(update::ASSET_NAME);
        let url = info.asset_url.clone();
        self.updates.stage_dir = Some(stage_dir);
        self.updates.stage = UpdateStage::Downloading;
        self.notify(self.tr("Downloading update…", "正在下载更新…"));
        self.spawn_job(
            w,
            "update-download",
            "download-file",
            json!({
                "url": url,
                "path": zip_path,
                "httpsOnly": update::https_only(&url),
                "userAgent": update::user_agent(),
                "maxBytes": 67_108_864u64,
            }),
        );
    }

    pub(super) fn update_dialog_choice(
        &mut self,
        id: &str,
        secondary: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match id {
            "update-available" => {
                let Some(info) = self.updates.release.clone() else {
                    return;
                };
                if secondary {
                    mac::call("open", json!({"url": info.html_url}));
                    return;
                }
                let Some(target) = update::current_app_bundle() else {
                    self.prompt_manual_update();
                    return;
                };
                if !update::target_writable(&target) {
                    self.prompt_manual_update();
                    return;
                }
                if info.asset_sha256.is_some() {
                    self.start_update_download(w);
                } else if let Some(checksums_url) = info.checksums_url {
                    self.updates.stage = UpdateStage::FetchingChecksums;
                    self.notify(self.tr("Fetching checksums…", "正在获取校验信息…"));
                    self.spawn_job(
                        w,
                        "update-checksums",
                        "http-get",
                        json!({
                            "url": checksums_url,
                            "httpsOnly": update::https_only(&checksums_url),
                            "userAgent": update::user_agent(),
                        }),
                    );
                } else {
                    self.fail_update(
                        self.tr(
                            "Release is missing SHA-256 checksum.",
                            "发布缺少 SHA-256 校验信息，已停止自动更新。",
                        ),
                        true,
                    );
                }
            }
            "update-manual" | "update-failed" => {
                let url = self
                    .updates
                    .release
                    .as_ref()
                    .map(|r| r.html_url.as_str())
                    .unwrap_or("https://github.com/imal1/milktown/releases/latest");
                mac::call("open", json!({"url": url}));
            }
            "update-ready" => {
                if let Some(prepared) = self.updates.prepared.take() {
                    if let Some(old) = cx.global_mut::<Runtime>().pending_update.replace(prepared) {
                        old.cleanup();
                    }
                    request_quit(cx);
                }
            }
            _ => (),
        }
    }
}
