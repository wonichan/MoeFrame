use super::{
    repair::{
        default_document, ensure_table, instance_table_mut, keep_newest_history, move_targets_item,
        parse_document, refresh_instance_view, string_array_item,
    },
    sanitize_move_targets, Animation, AppearanceMode, BuiltinFrame, Config, MoveTarget,
    PlaybackMode, ResumeConfig,
};
use crate::edge_dock::EdgeDock;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};
use toml_edit::{value, DocumentMut};

/// 持有已解析文档的配置存储：保存时只改目标字段，其余内容（合法手改、未知键、注释）原样保留。
///
/// 写入纪律（多实例吸附专题工单 01）：内存里的文档只是上次读写的
/// 快照，绝不直接拿它覆写磁盘。每次写回都先重读磁盘当前文档、在
/// 新文档上重新解析出配置视图，再只施加本次改动后写回——另一个
/// 实例刚写下的字段（它的实例段、它改的全局键）因此原样保留。
/// 磁盘文档读不出或不可解析时才退回内存快照，避免把可读性问题
/// 变成数据丢失。
pub struct ConfigStore {
    path: std::path::PathBuf,
    document: DocumentMut,
    config: Config,
    instance_number: u32,
}

impl ConfigStore {
    /// 以 1 号实例身份读取并修复配置（单实例口径，与多实例前的
    /// 行为一致）。
    pub fn load(path: &Path) -> Self {
        Self::load_for_instance(path, 1)
    }

    /// 读取并修复配置；文件缺失或不可解析时得到默认配置。修复结果立即写回。
    /// 本实例的图库与几何取自编号对应的实例段；没有实例段的老
    /// 配置在此迁移一次（1 号继承顶层图库与 `[window]`）。
    pub fn load_for_instance(path: &Path, instance_number: u32) -> Self {
        let instance_number = instance_number.max(1);
        let mut repaired = false;
        let raw_text = {
            let _read_lock = acquire_shared_lock(path);
            fs::read_to_string(path)
        };
        let mut document = match raw_text {
            Ok(text) => match text.parse::<DocumentMut>() {
                Ok(document) => document,
                Err(_) => {
                    repaired = true;
                    default_document()
                }
            },
            Err(_) => {
                repaired = true;
                default_document()
            }
        };
        let config = parse_document(&mut document, instance_number, &mut repaired);
        let mut store = Self {
            path: path.to_owned(),
            document,
            config,
            instance_number,
        };
        if repaired {
            // 修复写回也走写入纪律的唯一通道（审查修复 S2）：update
            // 会持锁重读磁盘当前文档并在新文档上重跑修复/迁移（修复与
            // 迁移都是幂等的），另一个实例在首次读入之后刚写下的
            // 字段不会被本实例的启动快照覆写。
            // A failed write-back must not crash startup; the in-memory config is already legal.
            let _ = store.update(|_, _| {});
        }
        store
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// 本存储所属的实例编号。
    pub fn instance_number(&self) -> u32 {
        self.instance_number
    }

    /// 单字段保存的共用骨架（写入纪律的唯一通道）：持跨进程互斥锁
    /// 重读磁盘当前文档 → 在新文档上重解析配置视图 → 只施加本次改动
    /// → 经同目录临时文件原子替换写回。几何落盘、续播落盘、设置落盘、
    /// 退出冲刷、迁移写回与 load 的修复写回全部经这里，消除双开并发
    /// 丢失更新与写半截撕裂读。
    fn update(
        &mut self,
        apply: impl FnOnce(&mut toml_edit::DocumentMut, &mut Config),
    ) -> io::Result<()> {
        let _write_lock = acquire_exclusive_lock(&self.path)?;
        let mut document = match fs::read_to_string(&self.path) {
            Ok(text) => match text.parse::<DocumentMut>() {
                Ok(document) => document,
                Err(_) => self.document.clone(),
            },
            Err(_) => self.document.clone(),
        };
        let mut repaired = false;
        let mut config = parse_document(&mut document, self.instance_number, &mut repaired);
        apply(&mut document, &mut config);
        // apply 只改文档与视图的便捷字段；实例段快照以改后的文档为准重读。
        refresh_instance_view(&document, self.instance_number, &mut config);
        self.document = document;
        self.config = config;
        self.write()
    }

    /// 保存图片文件夹（首次选择或菜单重选时调用）：只改本实例段
    /// 的 `image_folder`，其余实例段与全局字段不动。
    pub fn set_image_folder(&mut self, folder: Option<&str>) -> io::Result<()> {
        let folder = folder.map(str::to_owned);
        let number = self.instance_number;
        self.update(|document, config| {
            let Some(entry) = instance_table_mut(document, number) else {
                return;
            };
            match &folder {
                Some(folder) => {
                    entry["image_folder"] = value(folder.clone());
                    config.image_folder = Some(folder.clone());
                }
                None => {
                    entry.remove("image_folder");
                    config.image_folder = None;
                }
            }
        })
    }

    /// 保存开机自启的配置镜像（工单 21）：真实状态在系统 Run 项里，
    /// 这里只保存与实际状态对齐后的镜像值（切换成功后或启动对齐时）。
    pub fn set_autostart(&mut self, enabled: bool) -> io::Result<()> {
        self.update(|document, config| {
            document["general"]["autostart"] = value(enabled);
            config.general.autostart = enabled;
        })
    }

    /// 保存窗口吸附全局开关（多实例吸附专题工单 02）：只改
    /// general.window_snap 一个键，走既有写入纪律（重读磁盘后只施
    /// 加本次改动），不开第二条覆写路径。
    pub fn set_window_snap(&mut self, enabled: bool) -> io::Result<()> {
        self.update(|document, config| {
            document["general"]["window_snap"] = value(enabled);
            config.general.window_snap = enabled;
        })
    }

    /// 保存贴边停靠全局模式（贴边停靠专题工单 01）：只改
    /// general.edge_dock 一个键，走既有写入纪律。
    pub fn set_edge_dock(&mut self, dock: EdgeDock) -> io::Result<()> {
        self.update(|document, config| {
            document["general"]["edge_dock"] = value(dock.as_str());
            config.general.edge_dock = dock;
        })
    }

    /// 保存本实例的「在运行」标记（多实例吸附专题工单 04）：启动
    /// 置位、正常退出清除，走同一条写入纪律通道，只改本实例段的
    /// running 一个键，其他实例段的标记原样保留。
    pub fn set_instance_running(&mut self, running: bool) -> io::Result<()> {
        let number = self.instance_number;
        self.update(|document, config| {
            let Some(entry) = instance_table_mut(document, number) else {
                return;
            };
            entry["running"] = value(running);
            if let Some(mine) = config
                .instances
                .iter_mut()
                .find(|instance| instance.number == number)
            {
                mine.running = running;
            }
        })
    }

    /// 配置文件路径（工单 04）：宿主的全局同步轮询按它 stat 修改时间。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 全局同步的只读重读（多实例吸附专题工单 04）：重读磁盘当前
    /// 文档，只把全局段（recursive / playback / display / general / move_targets）
    /// 的新值换进内存视图并返回全局快照；任何实例段（图库、几何、
    /// 在运行标记）与实例段快照一律不碰，本方法永不写回磁盘——
    /// 盘上文档的字段修复只在内存副本上做，落盘仍归各实例自己的
    /// 写入纪律通道。读不出或不可解析时返回当前内存里的全局值。
    pub fn reload_globals(&mut self) -> crate::global_sync::GlobalSettings {
        let raw_text = {
            let _read_lock = acquire_shared_lock(&self.path);
            fs::read_to_string(&self.path)
        };
        if let Ok(text) = raw_text {
            if let Ok(mut document) = text.parse::<DocumentMut>() {
                let mut repaired = false;
                let fresh = parse_document(&mut document, self.instance_number, &mut repaired);
                self.config.recursive = fresh.recursive;
                self.config.playback = fresh.playback;
                self.config.display = fresh.display;
                self.config.general = fresh.general;
                self.config.move_targets = fresh.move_targets;
            }
        }
        crate::global_sync::GlobalSettings::from_config(&self.config)
    }

    /// 保存常用移动目录列表（图片整理专题工单 02）：只改全局段的
    /// `[[move_targets]]`（空列表时移除该键保持文件整洁），严格走
    /// 重读磁盘再单点改写纪律，不触碰实例段与其他全局键。
    pub fn set_move_targets(&mut self, targets: &[MoveTarget]) -> io::Result<()> {
        let cleaned = sanitize_move_targets(targets);
        self.update(|document, config| {
            let root = document.as_table_mut();
            root.remove("move_targets");
            if !cleaned.is_empty() {
                root["move_targets"] = move_targets_item(&cleaned);
            }
            config.move_targets = cleaned;
        })
    }

    /// 保存窗口几何（工单 20）：位置与尺寸跨启动恢复；x/y 为 None 时
    /// 删除对应键（回到「无存档位置」）。只动本实例段的 window 表，
    /// 其余实例段与全局字段保留。
    pub fn set_window_geometry(
        &mut self,
        x: Option<i64>,
        y: Option<i64>,
        width: u32,
        height: u32,
    ) -> io::Result<()> {
        let number = self.instance_number;
        self.update(|document, config| {
            let Some(entry) = instance_table_mut(document, number) else {
                return;
            };
            let mut ignored = false;
            let window = ensure_table(entry, "window", &mut ignored);
            for (key, val) in [("x", x), ("y", y)] {
                match val {
                    Some(v) => window[key] = value(v),
                    None => {
                        window.remove(key);
                    }
                }
            }
            window["width"] = value(i64::from(width));
            window["height"] = value(i64::from(height));
            config.window.x = x;
            config.window.y = y;
            config.window.width = width;
            config.window.height = height;
        })
    }

    /// 保存外观模式（V2 相框外观专题工单 01）：只改 display.appearance，
    /// 其余字段原样保留。
    pub fn set_appearance_mode(&mut self, mode: AppearanceMode) -> io::Result<()> {
        self.update(|document, config| {
            document["display"]["appearance"] = value(mode.as_str());
            config.display.appearance = mode;
        })
    }

    /// 保存内置画框参数（V2 相框外观专题工单 02）：只改 display 的
    /// frame_preset / frame_width / mat_width 三键，其余字段原样保留。
    pub fn set_builtin_frame(&mut self, frame: BuiltinFrame) -> io::Result<()> {
        self.update(|document, config| {
            document["display"]["frame_preset"] = value(frame.preset.as_str());
            document["display"]["frame_width"] = value(f64::from(frame.frame_width));
            document["display"]["mat_width"] = value(f64::from(frame.mat_width));
            config.display.frame = frame;
        })
    }

    /// 保存自定义相框图的路径（V2 相框外观专题工单 03）：只改
    /// display.frame_art，None 时删键；其余字段原样保留。
    pub fn set_frame_art_path(&mut self, path: Option<&str>) -> io::Result<()> {
        let path = path.map(str::to_owned);
        self.update(|document, config| match &path {
            Some(path) => {
                document["display"]["frame_art"] = value(path.clone());
                config.display.frame_art = Some(path.clone());
            }
            None => {
                if let Some(table) = document["display"].as_table_mut() {
                    table.remove("frame_art");
                }
                config.display.frame_art = None;
            }
        })
    }

    /// 保存切换动画档位（切换动画专题工单 01）：只改 playback.animation，
    /// 其余字段原样保留。
    pub fn set_animation(&mut self, animation: Animation) -> io::Result<()> {
        self.update(|document, config| {
            document["playback"]["animation"] = value(animation.as_str());
            config.playback.animation = animation;
        })
    }

    /// 保存播放模式（工单 12）：只改 playback.mode，其余字段原样保留。
    pub fn set_playback_mode(&mut self, mode: PlaybackMode) -> io::Result<()> {
        self.update(|document, config| {
            document["playback"]["mode"] = value(mode.as_str());
            config.playback.mode = mode;
        })
    }

    /// 保存本实例的跨启动恢复状态（工单 13 + 多实例隔离）：当前图、本轮进度与
    /// 历史一并落盘到本实例自己的 `[[instances]]` 段中，历史只留最近 512 条；
    /// 其余实例段与全局字段原样保留。
    pub fn save_resume_state(
        &mut self,
        current: Option<&str>,
        seen: &[String],
        history: &[String],
    ) -> io::Result<()> {
        let current = current.map(str::to_owned);
        let seen = seen.to_vec();
        let mut history = history.to_vec();
        keep_newest_history(&mut history);
        let number = self.instance_number;
        self.update(|document, config| {
            let Some(entry) = instance_table_mut(document, number) else {
                return;
            };
            match &current {
                Some(path) => entry["current_image"] = value(path.clone()),
                None => {
                    entry.remove("current_image");
                }
            }
            if seen.is_empty() {
                entry.remove("round_seen");
            } else {
                entry["round_seen"] = string_array_item(&seen);
            }
            if history.is_empty() {
                entry.remove("history");
            } else {
                entry["history"] = string_array_item(&history);
            }
            config.resume = ResumeConfig {
                current_image: current,
                round_seen: seen,
                history,
            };
        })
    }

    /// 保存轮播间隔（工单 11）：只改 playback.interval_secs，其余字段原样保留。
    pub fn set_interval_secs(&mut self, secs: i64) -> io::Result<()> {
        self.update(|document, config| {
            document["playback"]["interval_secs"] = value(secs);
            config.playback.interval_secs = secs;
        })
    }

    fn write(&self) -> io::Result<()> {
        atomic_write_file(&self.path, &self.document.to_string())
    }
}

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn config_lock_path(config_path: &Path) -> PathBuf {
    let mut name = config_path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("config.toml"));
    name.push(".lock");
    config_path.with_file_name(name)
}

fn acquire_shared_lock(config_path: &Path) -> Option<fs::File> {
    let parent = config_path.parent()?;
    if !parent.as_os_str().is_empty() && !parent.exists() {
        return None;
    }
    let lock_path = config_lock_path(config_path);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)
        .ok()?;
    file.lock_shared().ok()?;
    Some(file)
}

fn acquire_exclusive_lock(config_path: &Path) -> io::Result<fs::File> {
    if let Some(parent) = config_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let lock_path = config_lock_path(config_path);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    file.lock()?;
    Ok(file)
}

fn atomic_write_file(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if path.is_dir() {
        return Err(io::Error::other("config target path is a directory"));
    }
    let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("config.toml"));
    tmp_name.push(format!(".{}.{}.tmp", std::process::id(), seq));
    let tmp_path = path.with_file_name(tmp_name);

    let write_result = (|| -> io::Result<()> {
        let mut tmp_file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)?;
        tmp_file.write_all(content.as_bytes())?;
        tmp_file.flush()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    let mut last_err = None;
    for attempt in 0..6 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied && !path.is_dir() => {
                last_err = Some(err);
                if attempt < 5 {
                    thread::sleep(Duration::from_millis(5));
                }
            }
            Err(err) => {
                last_err = Some(err);
                break;
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(last_err.unwrap_or_else(|| io::Error::other("failed to replace config file")))
}
