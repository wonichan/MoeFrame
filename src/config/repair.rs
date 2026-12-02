use super::{
    normalize_move_target_path, Animation, AppearanceMode, BuiltinFrame, Config, DisplayConfig,
    FramePreset, GeneralConfig, InstanceConfig, MoveTarget, PlaybackConfig, PlaybackMode,
    ResumeConfig, WindowConfig, DEFAULT_FRAME_WIDTH, DEFAULT_INTERVAL_SECS, DEFAULT_MAT_WIDTH,
    DEFAULT_TEMPLATE, MAX_INTERVAL_SECS, MAX_LAYER_WIDTH, MIN_INTERVAL_SECS,
};
use crate::{edge_dock::EdgeDock, playlist::HISTORY_LIMIT};
use toml_edit::{value, DocumentMut, Item, Table};

pub(super) fn default_document() -> DocumentMut {
    DEFAULT_TEMPLATE
        .parse::<DocumentMut>()
        .expect("built-in default config template must parse")
}

/// 逐字段校验：合法值保留，缺失或非法值写入默认值/钳制值并标记 repaired。
/// 实例段在此一并处理：无实例段时迁移一次（见 repair_instances），
/// 本实例段缺失时补一段默认值；返回的视图里图库与几何取本实例段。
pub(super) fn parse_document(
    document: &mut DocumentMut,
    instance_number: u32,
    repaired: &mut bool,
) -> Config {
    let root = document.as_table_mut();

    let recursive = repair_bool(root, "recursive", true, repaired);
    let mut instances = repair_instances(root, instance_number, repaired);

    let playback_table = ensure_table(root, "playback", repaired);
    let mode = match playback_table.get("mode").and_then(Item::as_str) {
        Some("sequential") => PlaybackMode::Sequential,
        Some("random") => PlaybackMode::Random,
        _ => {
            playback_table["mode"] = value("random");
            *repaired = true;
            PlaybackMode::Random
        }
    };
    let interval_secs = match playback_table.get("interval_secs") {
        Some(item) => match item.as_integer() {
            Some(raw) => {
                let clamped = raw.clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS);
                if clamped != raw {
                    playback_table["interval_secs"] = value(clamped);
                    *repaired = true;
                }
                clamped
            }
            None => {
                playback_table["interval_secs"] = value(DEFAULT_INTERVAL_SECS);
                *repaired = true;
                DEFAULT_INTERVAL_SECS
            }
        },
        None => {
            playback_table["interval_secs"] = value(DEFAULT_INTERVAL_SECS);
            *repaired = true;
            DEFAULT_INTERVAL_SECS
        }
    };
    let pause_on_hover = repair_bool(playback_table, "pause_on_hover", true, repaired);
    // 切换动画迁移（专题工单 01 + 收编工单 05）：none 是新旧共有的
    // 值，保留；fade 在对方两档时代是真实行为（交叉淡化），2026-11-23
    // 收编后映射到新 Fade 档，不再落卷页；旧值 slide 从未在我们的
    // 体系驱动过真实行为，与未知值一并落默认卷页并写回。
    let animation = match playback_table.get("animation").and_then(Item::as_str) {
        Some("none") => Animation::None,
        Some("curl") => Animation::Curl,
        Some("blinds") => Animation::Blinds,
        Some("ink") => Animation::Ink,
        Some("card") => Animation::Card,
        Some("pixel") => Animation::Pixel,
        Some("fade") => Animation::Fade,
        Some("random") => Animation::Random,
        _ => {
            playback_table["animation"] = value(Animation::Curl.as_str());
            *repaired = true;
            Animation::Curl
        }
    };

    let display_table = ensure_table(root, "display", repaired);
    if display_table.remove("fit_mode").is_some() {
        *repaired = true;
    }
    let show_filename = repair_bool(display_table, "show_filename", false, repaired);
    let appearance = match display_table.get("appearance").and_then(Item::as_str) {
        Some("minimal") => AppearanceMode::Minimal,
        Some("builtin") => AppearanceMode::Builtin,
        Some("custom") => AppearanceMode::Custom,
        _ => {
            display_table["appearance"] = value(AppearanceMode::Builtin.as_str());
            *repaired = true;
            AppearanceMode::Builtin
        }
    };
    let frame_preset = match display_table.get("frame_preset").and_then(Item::as_str) {
        Some("walnut") => FramePreset::Walnut,
        Some("oak") => FramePreset::Oak,
        Some("black") => FramePreset::Black,
        Some("white") => FramePreset::White,
        _ => {
            display_table["frame_preset"] = value(FramePreset::Walnut.as_str());
            *repaired = true;
            FramePreset::Walnut
        }
    };
    let frame_width =
        repair_layer_width(display_table, "frame_width", DEFAULT_FRAME_WIDTH, repaired);
    let mat_width = repair_layer_width(display_table, "mat_width", DEFAULT_MAT_WIDTH, repaired);
    // 相框图路径（工单 03）：缺失即未选（不写键）；不是字符串时
    // 删键按未选处理，不牵连同表其他字段。
    let frame_art = match display_table.get("frame_art") {
        Some(item) => match item.as_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                display_table.remove("frame_art");
                *repaired = true;
                None
            }
        },
        None => None,
    };

    let general_table = ensure_table(root, "general", repaired);
    let autostart = repair_bool(general_table, "autostart", false, repaired);
    let window_snap = repair_bool(general_table, "window_snap", true, repaired);
    let edge_dock = match general_table
        .get("edge_dock")
        .and_then(Item::as_str)
        .and_then(EdgeDock::from_config_str)
    {
        Some(dock) => dock,
        None => {
            general_table["edge_dock"] = value(EdgeDock::OFF.as_str());
            *repaired = true;
            EdgeDock::OFF
        }
    };
    let legacy_resume = extract_legacy_general_resume(general_table, repaired);
    if let Some(legacy_resume) = legacy_resume {
        migrate_legacy_resume_into_instance(root, &mut instances, instance_number, legacy_resume);
    }
    let move_targets = repair_move_targets(root, repaired);

    let mine = instances
        .iter()
        .find(|instance| instance.number == instance_number)
        .expect("repair_instances ensures the own section exists");
    let image_folder = mine.image_folder.clone();
    let window = mine.window.clone();
    let resume = mine.resume.clone();

    Config {
        image_folder,
        recursive,
        window,
        resume,
        instance_number,
        instances,
        playback: PlaybackConfig {
            mode,
            interval_secs,
            pause_on_hover,
            animation,
        },
        display: DisplayConfig {
            show_filename,
            appearance,
            frame: BuiltinFrame {
                preset: frame_preset,
                frame_width,
                mat_width,
            },
            frame_art,
        },
        general: GeneralConfig {
            autostart,
            window_snap,
            edge_dock,
        },
        move_targets,
    }
}

/// 常用移动目录表数组（`[[move_targets]]`）的字段级修复：
/// - 老配置缺失此段时默认为空向量，不标记 repaired；
/// - 丢弃非表、缺 `path`、空或纯空白 `path` 的坏项并标记 repaired；
/// - `alias` 非字符串或纯空白清为 None，有值则 trim 保留并按需标记 repaired；
/// - 重复路径（Windows 大小写不敏感、去掉非根目录尾部路径分隔符比较）
///   保留先出现的一项并标记 repaired。
fn repair_move_targets(root: &mut Table, repaired: &mut bool) -> Vec<MoveTarget> {
    let Some(item) = root.get("move_targets") else {
        return Vec::new();
    };
    match item {
        Item::ArrayOfTables(_) => {
            let array = root["move_targets"]
                .as_array_of_tables_mut()
                .expect("checked ArrayOfTables");
            let mut targets: Vec<MoveTarget> = Vec::new();
            let mut seen_keys: Vec<String> = Vec::new();
            let mut index = 0;
            while index < array.len() {
                let entry = array.get_mut(index).expect("index within array");
                let raw_path = entry.get("path").and_then(Item::as_str).map(str::to_owned);
                let Some(raw_path) = raw_path else {
                    array.remove(index);
                    *repaired = true;
                    continue;
                };
                let trimmed_path = raw_path.trim();
                if trimmed_path.is_empty() {
                    array.remove(index);
                    *repaired = true;
                    continue;
                }
                let key = normalize_move_target_path(trimmed_path);
                if seen_keys.contains(&key) {
                    array.remove(index);
                    *repaired = true;
                    continue;
                }
                if trimmed_path != raw_path {
                    entry["path"] = value(trimmed_path);
                    *repaired = true;
                }
                let alias = match entry.get("alias") {
                    None => None,
                    Some(item) => match item.as_str() {
                        Some(raw_alias) => {
                            let trimmed_alias = raw_alias.trim();
                            if trimmed_alias.is_empty() {
                                entry.remove("alias");
                                *repaired = true;
                                None
                            } else {
                                let owned = trimmed_alias.to_owned();
                                if trimmed_alias != raw_alias {
                                    entry["alias"] = value(owned.as_str());
                                    *repaired = true;
                                }
                                Some(owned)
                            }
                        }
                        None => {
                            entry.remove("alias");
                            *repaired = true;
                            None
                        }
                    },
                };
                seen_keys.push(key);
                targets.push(MoveTarget {
                    path: trimmed_path.to_owned(),
                    alias,
                });
                index += 1;
            }
            if targets.is_empty() {
                root.remove("move_targets");
            }
            targets
        }
        Item::Value(toml_edit::Value::Array(array)) => {
            let mut targets: Vec<MoveTarget> = Vec::new();
            let mut seen_keys: Vec<String> = Vec::new();
            let mut section_repaired = false;
            for elem in array.iter() {
                let Some(inline) = elem.as_inline_table() else {
                    section_repaired = true;
                    continue;
                };
                let Some(raw_path) = inline.get("path").and_then(toml_edit::Value::as_str) else {
                    section_repaired = true;
                    continue;
                };
                let trimmed_path = raw_path.trim();
                if trimmed_path.is_empty() {
                    section_repaired = true;
                    continue;
                }
                let key = normalize_move_target_path(trimmed_path);
                if seen_keys.contains(&key) {
                    section_repaired = true;
                    continue;
                }
                if trimmed_path != raw_path {
                    section_repaired = true;
                }
                let alias = match inline.get("alias") {
                    None => None,
                    Some(val) => match val.as_str() {
                        Some(raw_alias) => {
                            let trimmed_alias = raw_alias.trim();
                            if trimmed_alias.is_empty() {
                                section_repaired = true;
                                None
                            } else {
                                if trimmed_alias != raw_alias {
                                    section_repaired = true;
                                }
                                Some(trimmed_alias.to_owned())
                            }
                        }
                        None => {
                            section_repaired = true;
                            None
                        }
                    },
                };
                seen_keys.push(key);
                targets.push(MoveTarget {
                    path: trimmed_path.to_owned(),
                    alias,
                });
            }
            if section_repaired {
                *repaired = true;
                root.remove("move_targets");
                if !targets.is_empty() {
                    root["move_targets"] = move_targets_item(&targets);
                }
            }
            targets
        }
        _ => {
            root.remove("move_targets");
            *repaired = true;
            Vec::new()
        }
    }
}

pub(super) fn move_targets_item(targets: &[MoveTarget]) -> Item {
    let mut array = toml_edit::ArrayOfTables::new();
    for target in targets {
        let mut entry = Table::new();
        entry["path"] = value(target.path.as_str());
        if let Some(alias) = &target.alias {
            entry["alias"] = value(alias.as_str());
        }
        array.push(entry);
    }
    Item::ArrayOfTables(array)
}

/// 一个 window 表的字段修复（顶层迁移源与实例段共用）：x/y 非整数
/// 按无存档处理，宽高非法回默认，旧 `lock_aspect` 键移除。
fn repair_window_table(table: &mut Table, repaired: &mut bool) -> WindowConfig {
    if table.remove("lock_aspect").is_some() {
        *repaired = true;
    }
    WindowConfig {
        x: optional_i64(table, "x"),
        y: optional_i64(table, "y"),
        width: repair_dimension(table, "width", 480, repaired),
        height: repair_dimension(table, "height", 320, repaired),
    }
}

/// 实例段的修复与迁移：返回全部实例段的解析快照，并保证编号为
/// `instance_number` 的段存在（缺失时补默认段并标记 repaired）。
///
/// 迁移（只发生一次）：文档里没有 `instances` 数组时，把顶层
/// `image_folder` 与 `[window]` 按字段修复口径读出、写成 1 号段，
/// 再移除顶层两处原字段——之后文档已有实例段，本函数不会再走
/// 迁移分支。`instances` 不是数组表时整段丢弃后按无实例段处理。
/// 段内修复：编号缺失/非整数/小于 1/与先出现段重复的段整段丢弃；
/// 图库非字符串删键按未选；window 表走 repair_window_table。
fn repair_instances(
    root: &mut Table,
    instance_number: u32,
    repaired: &mut bool,
) -> Vec<InstanceConfig> {
    if !matches!(root.get("instances"), Some(Item::ArrayOfTables(_))) {
        if root.get("instances").is_some() {
            root.remove("instances");
            *repaired = true;
        }
        migrate_legacy_into_instance_one(root, repaired);
    }
    let array = root["instances"]
        .as_array_of_tables_mut()
        .expect("instances array ensured by migration");
    let mut instances: Vec<InstanceConfig> = Vec::new();
    let mut index = 0;
    while index < array.len() {
        let entry = array.get_mut(index).expect("index within array");
        let number = entry.get("number").and_then(Item::as_integer);
        let number = match number {
            Some(raw) if raw >= 1 && raw <= i64::from(u32::MAX) => raw as u32,
            _ => {
                array.remove(index);
                *repaired = true;
                continue;
            }
        };
        if instances.iter().any(|seen| seen.number == number) {
            array.remove(index);
            *repaired = true;
            continue;
        }
        let image_folder = match entry.get("image_folder") {
            Some(item) => match item.as_str() {
                Some(text) => Some(text.to_owned()),
                None => {
                    entry.remove("image_folder");
                    *repaired = true;
                    None
                }
            },
            None => None,
        };
        let window_table = ensure_table(entry, "window", repaired);
        let window = repair_window_table(window_table, repaired);
        // 在运行标记（工单 04）：合法布尔保留；非布尔删键按不在运行
        // 处理；缺失即不在运行（不强制写键，老段不因此被判修复）。
        let running = match entry.get("running") {
            Some(item) => match item.as_bool() {
                Some(value) => value,
                None => {
                    entry.remove("running");
                    *repaired = true;
                    false
                }
            },
            None => false,
        };
        let resume = repair_resume_fields(entry, repaired);
        instances.push(InstanceConfig {
            number,
            image_folder,
            window,
            running,
            resume,
        });
        index += 1;
    }
    if !instances.iter().any(|seen| seen.number == instance_number) {
        let mut entry = Table::new();
        entry["number"] = value(i64::from(instance_number));
        let mut window_table = Table::new();
        window_table["width"] = value(480);
        window_table["height"] = value(320);
        entry["window"] = Item::Table(window_table);
        array.push(entry);
        instances.push(InstanceConfig {
            number: instance_number,
            image_folder: None,
            window: WindowConfig::default(),
            running: false,
            resume: ResumeConfig::default(),
        });
        *repaired = true;
    }
    instances
}

/// 一张表内（实例段或旧版 `[general]`）的续播三字段校验与修复：
/// - `current_image` 非字符串删键按缺失；
/// - `round_seen` / `history` 分别走路径列表校验，损坏只丢弃自身；
/// - `history` 超 512 条截留最新并写回。
fn repair_resume_fields(table: &mut Table, repaired: &mut bool) -> ResumeConfig {
    let current_image = match table.get("current_image") {
        Some(item) => match item.as_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                table.remove("current_image");
                *repaired = true;
                None
            }
        },
        None => None,
    };
    let round_seen = repair_path_list(table, "round_seen", repaired);
    let mut history = repair_path_list(table, "history", repaired);
    if history.len() > HISTORY_LIMIT {
        keep_newest_history(&mut history);
        table["history"] = string_array_item(&history);
        *repaired = true;
    }
    ResumeConfig {
        current_image,
        round_seen,
        history,
    }
}

/// 从旧版 `[general]` 提取并移除全局续播三键（一次迁移）：
/// 只要 `[general]` 出现任一键即移除并标记 repaired，返回非空的合法状态供写入目标实例段。
fn extract_legacy_general_resume(
    general_table: &mut Table,
    repaired: &mut bool,
) -> Option<ResumeConfig> {
    let has_any = general_table.get("current_image").is_some()
        || general_table.get("round_seen").is_some()
        || general_table.get("history").is_some();
    if !has_any {
        return None;
    }
    let resume = repair_resume_fields(general_table, repaired);
    general_table.remove("current_image");
    general_table.remove("round_seen");
    general_table.remove("history");
    *repaired = true;
    if resume.is_empty() {
        None
    } else {
        Some(resume)
    }
}

fn path_belongs_to_folder(path: &str, folder: &str) -> bool {
    let folder_key = normalize_move_target_path(folder);
    let path_key = normalize_move_target_path(path);
    if folder_key.is_empty() || !path_key.starts_with(&folder_key) {
        return false;
    }
    if folder_key.ends_with('\\') || folder_key.ends_with('/') {
        return true;
    }
    matches!(
        path_key.as_bytes().get(folder_key.len()),
        Some(b'\\') | Some(b'/')
    )
}

/// 将旧版 `[general]` 的续播状态迁入最匹配的空闲实例段：
/// 优先按 `current_image` 所属图库匹配路径最长的实例段（避免双开升级后把 2 号的进度误归 1 号），
/// 无匹配时回退到 1 号段（单实例老配置同路），仍无则回退到当前实例段。
fn migrate_legacy_resume_into_instance(
    root: &mut Table,
    instances: &mut [InstanceConfig],
    fallback_number: u32,
    legacy: ResumeConfig,
) {
    let matched_number = legacy.current_image.as_deref().and_then(|current| {
        instances
            .iter()
            .filter(|inst| inst.resume.is_empty())
            .filter_map(|inst| {
                let folder = inst.image_folder.as_deref()?;
                if path_belongs_to_folder(current, folder) {
                    Some((inst.number, normalize_move_target_path(folder).len()))
                } else {
                    None
                }
            })
            .max_by_key(|(_, folder_len)| *folder_len)
            .map(|(number, _)| number)
    });
    let target_number = matched_number
        .or_else(|| {
            instances
                .iter()
                .find(|inst| inst.number == 1 && inst.resume.is_empty())
                .map(|inst| inst.number)
        })
        .or_else(|| {
            instances
                .iter()
                .find(|inst| inst.number == fallback_number && inst.resume.is_empty())
                .map(|inst| inst.number)
        });
    let Some(target_number) = target_number else {
        return;
    };
    if let Some(array) = root
        .get_mut("instances")
        .and_then(Item::as_array_of_tables_mut)
    {
        if let Some(entry) = array.iter_mut().find(|entry| {
            entry.get("number").and_then(Item::as_integer) == Some(i64::from(target_number))
        }) {
            if let Some(current) = &legacy.current_image {
                entry["current_image"] = value(current.clone());
            }
            if !legacy.round_seen.is_empty() {
                entry["round_seen"] = string_array_item(&legacy.round_seen);
            }
            if !legacy.history.is_empty() {
                entry["history"] = string_array_item(&legacy.history);
            }
        }
    }
    if let Some(target) = instances
        .iter_mut()
        .find(|inst| inst.number == target_number)
    {
        target.resume = legacy;
    }
}

/// 迁移本体：顶层图库与 `[window]` 读出后写成 1 号段并移除原字段。
/// 顶层两处都缺失时 1 号段就是默认段（新装首启与老配置同路）。
fn migrate_legacy_into_instance_one(root: &mut Table, repaired: &mut bool) {
    let image_folder = root
        .get("image_folder")
        .and_then(Item::as_str)
        .map(str::to_owned);
    let mut legacy_window = match root.get_mut("window") {
        Some(Item::Table(table)) => repair_window_table(table, repaired),
        _ => WindowConfig::default(),
    };
    if root.remove("image_folder").is_some() {
        *repaired = true;
    }
    if root.remove("window").is_some() {
        *repaired = true;
    }
    let mut entry = Table::new();
    entry["number"] = value(1);
    if let Some(folder) = &image_folder {
        entry["image_folder"] = value(folder.clone());
    }
    let mut window_table = Table::new();
    if let Some(x) = legacy_window.x.take() {
        window_table["x"] = value(x);
    }
    if let Some(y) = legacy_window.y.take() {
        window_table["y"] = value(y);
    }
    window_table["width"] = value(i64::from(legacy_window.width));
    window_table["height"] = value(i64::from(legacy_window.height));
    entry["window"] = Item::Table(window_table);
    let mut array = toml_edit::ArrayOfTables::new();
    array.push(entry);
    root["instances"] = Item::ArrayOfTables(array);
    *repaired = true;
}

/// 按编号找实例段的可变引用：写回路径只允许经它碰实例段。
/// parse_document 已保证本实例段存在，找不到返回 None 供调用方
/// 安全跳过（不凭空造段覆写文档）。
pub(super) fn instance_table_mut(document: &mut DocumentMut, number: u32) -> Option<&mut Table> {
    let array = document
        .as_table_mut()
        .get_mut("instances")?
        .as_array_of_tables_mut()?;
    array
        .iter_mut()
        .find(|entry| entry.get("number").and_then(Item::as_integer) == Some(i64::from(number)))
}

/// 以文档当前内容刷新配置视图的实例部分（图库、几何、段快照）：
/// update 在 apply 之后调用，保证内存视图与刚写回的文档一致。
pub(super) fn refresh_instance_view(document: &DocumentMut, number: u32, config: &mut Config) {
    let mut instances = Vec::new();
    if let Some(array) = document
        .as_table()
        .get("instances")
        .and_then(Item::as_array_of_tables)
    {
        for entry in array.iter() {
            let Some(raw) = entry.get("number").and_then(Item::as_integer) else {
                continue;
            };
            if raw < 1 || raw > i64::from(u32::MAX) {
                continue;
            }
            let image_folder = entry
                .get("image_folder")
                .and_then(Item::as_str)
                .map(str::to_owned);
            let window = match entry.get("window").and_then(Item::as_table) {
                Some(table) => WindowConfig {
                    x: optional_i64(table, "x"),
                    y: optional_i64(table, "y"),
                    width: table
                        .get("width")
                        .and_then(Item::as_integer)
                        .filter(|raw| *raw > 0 && *raw <= i64::from(u32::MAX))
                        .map(|raw| raw as u32)
                        .unwrap_or(480),
                    height: table
                        .get("height")
                        .and_then(Item::as_integer)
                        .filter(|raw| *raw > 0 && *raw <= i64::from(u32::MAX))
                        .map(|raw| raw as u32)
                        .unwrap_or(320),
                },
                None => WindowConfig::default(),
            };
            let running = entry
                .get("running")
                .and_then(Item::as_bool)
                .unwrap_or(false);
            let resume = read_resume_fields(entry);
            instances.push(InstanceConfig {
                number: raw as u32,
                image_folder,
                window,
                running,
                resume,
            });
        }
    }
    if let Some(mine) = instances.iter().find(|seen| seen.number == number) {
        config.image_folder = mine.image_folder.clone();
        config.window = mine.window.clone();
        config.resume = mine.resume.clone();
    }
    config.instances = instances;
}

fn read_resume_fields(table: &Table) -> ResumeConfig {
    let current_image = table
        .get("current_image")
        .and_then(Item::as_str)
        .map(str::to_owned);
    let round_seen = read_path_list(table, "round_seen");
    let mut history = read_path_list(table, "history");
    keep_newest_history(&mut history);
    ResumeConfig {
        current_image,
        round_seen,
        history,
    }
}

fn read_path_list(table: &Table, key: &str) -> Vec<String> {
    let Some(array) = table.get(key).and_then(Item::as_array) else {
        return Vec::new();
    };
    let mut values = Vec::with_capacity(array.len());
    for entry in array.iter() {
        let Some(text) = entry.as_str() else {
            return Vec::new();
        };
        values.push(text.to_owned());
    }
    values
}

/// 历史只留最近 512 条（保存与修复共用同一条上限规则）。
pub(super) fn keep_newest_history(history: &mut Vec<String>) {
    if history.len() > HISTORY_LIMIT {
        let overflow = history.len() - HISTORY_LIMIT;
        history.drain(..overflow);
    }
}

/// 路径列表字段（本轮进度/历史）的修复：缺失即空；不是字符串数组时整字段
/// 丢弃并按缺失处理，不牵连其他字段。
fn repair_path_list(table: &mut Table, key: &str, repaired: &mut bool) -> Vec<String> {
    let parsed: Option<Vec<String>> = match table.get(key) {
        None => return Vec::new(),
        Some(item) => match item.as_array() {
            Some(array) => {
                let mut values = Vec::with_capacity(array.len());
                let mut valid = true;
                for entry in array.iter() {
                    match entry.as_str() {
                        Some(text) => values.push(text.to_owned()),
                        None => {
                            valid = false;
                            break;
                        }
                    }
                }
                valid.then_some(values)
            }
            None => None,
        },
    };
    match parsed {
        Some(values) => values,
        None => {
            table.remove(key);
            *repaired = true;
            Vec::new()
        }
    }
}

pub(super) fn string_array_item(values: &[String]) -> Item {
    let mut array = toml_edit::Array::new();
    for value in values {
        array.push(value.as_str());
    }
    Item::Value(toml_edit::Value::Array(array))
}

pub(super) fn ensure_table<'a>(
    root: &'a mut Table,
    key: &str,
    repaired: &mut bool,
) -> &'a mut Table {
    if !matches!(root.get(key), Some(Item::Table(_))) {
        if root.get(key).is_some() {
            root.remove(key);
        }
        root[key] = toml_edit::Item::Table(Table::new());
        *repaired = true;
    }
    root[key].as_table_mut().expect("table just ensured")
}

fn repair_bool(table: &mut Table, key: &str, default: bool, repaired: &mut bool) -> bool {
    match table.get(key).and_then(Item::as_bool) {
        Some(value) => value,
        None => {
            table[key] = value(default);
            *repaired = true;
            default
        }
    }
}

fn repair_dimension(table: &mut Table, key: &str, default: u32, repaired: &mut bool) -> u32 {
    match table.get(key).and_then(Item::as_integer) {
        Some(raw) if raw > 0 && raw <= i64::from(u32::MAX) => raw as u32,
        _ => {
            table[key] = value(i64::from(default));
            *repaired = true;
            default
        }
    }
}

/// 画框层宽字段（框宽 / 卡纸宽）的修复：整数与浮点都收，钳制到
/// [0, MAX_LAYER_WIDTH]；缺失、非数值或非有限值回默认。钳制与
/// 回退都写回并标记 repaired（与 interval_secs 的修复口径一致）；
/// 合法整数原样保留，不改写其表示。
fn repair_layer_width(table: &mut Table, key: &str, default: f32, repaired: &mut bool) -> f32 {
    let raw = table.get(key).and_then(|item| {
        item.as_float()
            .or_else(|| item.as_integer().map(|raw| raw as f64))
    });
    match raw {
        Some(raw) if raw.is_finite() => {
            let clamped = (raw as f32).clamp(0.0, MAX_LAYER_WIDTH);
            if clamped != raw as f32 {
                table[key] = value(f64::from(clamped));
                *repaired = true;
            }
            clamped
        }
        _ => {
            table[key] = value(f64::from(default));
            *repaired = true;
            default
        }
    }
}

fn optional_i64(table: &Table, key: &str) -> Option<i64> {
    table.get(key).and_then(Item::as_integer)
}
