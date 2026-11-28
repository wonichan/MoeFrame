//! 窗口几何：拖动改尺寸与恢复默认。

use super::*;

impl FrameApp {
    /// 返回本帧发出的内尺寸请求；调用者不能把请求视为已经落地。
    pub(crate) fn update_window_geometry(&mut self, ctx: &egui::Context) -> Option<[f32; 2]> {
        let completed_gesture = super::snap_subclass::take_completed_gesture();
        self.update_window_geometry_with(ctx, completed_gesture)
    }

    pub(crate) fn update_window_geometry_with(
        &mut self,
        ctx: &egui::Context,
        completed_gesture: Option<super::snap_subclass::ModalGestureOutcome>,
    ) -> Option<[f32; 2]> {
        let pixels_per_point = ctx.pixels_per_point();
        // 原生拖动/缩放手势结束（模态循环已正常完成或主键已抬起）的这一帧：
        // 在构建几何观察前清手势旗标，让本帧 pointer_down 如实为假，几何机
        // 据此在松手帧立刻完成宽高比锁定并只触发一次贴边停靠重排。
        let cleared_native_gesture = self.native_gesture.is_some()
            && (completed_gesture.is_some() || !primary_button_down());
        if cleared_native_gesture {
            self.native_gesture = None;
            if self.solo_drag {
                // Shift 拖动（工单 03 手势开始采样、工单 06 清
                // 属性语义）：独走已由子类化层在拖动开始执行，
                // 这里只收尾旗标。
                self.solo_drag = false;
            }
        }
        // 锚边邻居刷新（工单 06）：只在已唤醒的帧上枚举一次伙伴
        // （含各伙伴与本窗的基座属性），按「属性关系 + 直接接
        // 触」派生锚边与菜单脱离的出现条件；不新增任何唤醒——
        // 静止零重绘口径回到无吸附专题轮询的基线（工单 03 的轮
        // 询跟随已整段拆除，整组联动由子类化层领队搬运）。
        if moe_frame::edge_dock::effective_window_snap(self.window_snap, self.dock.mode)
            && self.core.frame_visible()
        {
            let own_rect = ctx.input(|input| input.viewport().outer_rect).map(|rect| {
                moe_frame::snap::WindowRect::from_pos_size(
                    [rect.min.x, rect.min.y],
                    [rect.width(), rect.height()],
                )
            });
            if let (Some(rect), Some((monitor, work_area))) = (
                own_rect,
                super::snap_enum::own_monitor_work_area(self.hwnd, pixels_per_point),
            ) {
                let own_frame = moe_frame::snap::PartnerFrame {
                    rect,
                    monitor,
                    work_area,
                };
                let partners = super::snap_enum::relation_partners(self.hwnd, pixels_per_point);
                let own_id = self.hwnd as u64;
                let mut relations: Vec<moe_frame::snap_group::SnapRelation> = partners
                    .iter()
                    .filter_map(|partner| {
                        partner
                            .base
                            .map(|base| moe_frame::snap_group::SnapRelation {
                                subordinate: partner.id,
                                base,
                            })
                    })
                    .collect();
                let own_base = super::snap_enum::read_base(own_id);
                if let Some(base) = own_base {
                    relations.push(moe_frame::snap_group::SnapRelation {
                        subordinate: own_id,
                        base,
                    });
                }
                let contacts = moe_frame::snap_group::direct_contact_ids(own_frame, &partners);
                let neighbours =
                    moe_frame::snap_group::anchor_neighbour_ids(own_id, &relations, &contacts);
                self.snap_anchor =
                    moe_frame::snap_group::anchor_edges(own_frame, &partners, &neighbours);
                // 菜单脱离出现条件（审查修复 F5 改定）：本窗有基
                // 座属性，或有直接从属指向本窗——存量接触无属性
                // 关系不再触发该项。
                self.snap_detach_available = moe_frame::snap_group::snap_detach_available(
                    own_base.is_some(),
                    partners.iter().any(|partner| partner.base == Some(own_id)),
                );
            }
        } else {
            self.snap_detach_available = false;
            self.snap_anchor.clear();
        }
        let gesture_released = completed_gesture.is_some() || cleared_native_gesture;
        let native_gesture = self.native_gesture.is_some();
        let edge_dock_active = self.dock.mode.is_active();
        let (observation, focused) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                GeomObservation {
                    outer_pos: viewport.outer_rect.map(|rect| [rect.min.x, rect.min.y]),
                    outer_size: viewport
                        .outer_rect
                        .map(|rect| [rect.width(), rect.height()]),
                    inner: viewport
                        .inner_rect
                        .map(|rect| [rect.width(), rect.height()]),
                    monitor: viewport.monitor_size.map(|size| [size.x, size.y]),
                    pointer_down: !gesture_released && (input.pointer.any_down() || native_gesture),
                    work_area: monitor_work_area(self.hwnd, pixels_per_point),
                    frame_visible: self.core.frame_visible(),
                    now_secs: input.time,
                    // 生效内距（工单 03：自定义相框图按当前内宽缩放，
                    // 回退时按内置）；内宽取不到时按系数 1 处理。
                    insets: self.effective_insets(
                        viewport.inner_rect.map(|rect| rect.width()).unwrap_or(0.0),
                    ),
                    snap_anchor: self.snap_anchor.clone(),
                    edge_dock_active,
                },
                viewport.focused,
            )
        });
        if let Some(inner) = observation.inner {
            let changed = self.debug_last_inner.is_none_or(|last| {
                (last[0] - inner[0]).abs() > 0.5 || (last[1] - inner[1]).abs() > 0.5
            });
            if changed {
                resize_debug_record(
                        "inner_size_observed",
                        &format!(
                            "inner={inner:?} outer={:?} pointer_down={} focused={focused:?} ui_ms={:.0}",
                            observation.outer_size,
                            observation.pointer_down,
                            observation.now_secs * 1000.0
                        ),
                    );
                self.debug_last_inner = Some(inner);
            }
        }
        let commands = self.geometry.observe(&observation);
        let mut requested_size = None;
        for command in &commands {
            if let GeomCommand::SetInnerSize(requested) = command {
                requested_size = Some(*requested);
                resize_debug_record(
                        "inner_size_command",
                        &format!(
                            "observed={:?} requested={requested:?} pointer_down={} focused={focused:?} ui_ms={:.0}",
                            observation.inner,
                            observation.pointer_down,
                            observation.now_secs * 1000.0
                        ),
                    );
            }
        }
        self.execute_geometry_commands(ctx, commands);
        if self.dock.mode.is_active() && self.core.frame_visible() && self.hwnd != 0 {
            if let Some(outcome) = completed_gesture {
                self.handle_completed_edge_dock_gesture(ctx, outcome, requested_size);
                self.dock.startup_applied = true;
                self.dock.append_on_startup = false;
            } else if requested_size.is_some() || !self.dock.startup_applied {
                let order = if self.dock.startup_applied {
                    moe_frame::edge_dock::DockOrderMode::PreserveOrder
                } else if self.dock.append_on_startup {
                    moe_frame::edge_dock::DockOrderMode::AppendEnd {
                        appended_id: self.hwnd as u64,
                    }
                } else {
                    moe_frame::edge_dock::DockOrderMode::ByPosition
                };
                self.relayout_edge_dock_own_monitor(ctx, requested_size, order);
                self.dock.startup_applied = true;
                self.dock.append_on_startup = false;
            } else if !observation.pointer_down {
                if let Some(actual_rect) = super::snap_enum::partner_rect_physical(self.hwnd as u64)
                {
                    let actual_size = physical_outer_size(actual_rect);
                    let waiting_resize = self.dock.pending_resize.is_some_and(|pending| {
                        actual_size == pending.pre_size && now_ms(ctx) < pending.deadline_ms
                    });
                    if !waiting_resize {
                        self.dock.pending_resize = None;
                        if self.dock.last_outer_size != Some(actual_size) {
                            self.relayout_edge_dock_own_monitor(
                                ctx,
                                None,
                                moe_frame::edge_dock::DockOrderMode::PreserveOrder,
                            );
                        }
                    }
                }
            }
        }
        requested_size
    }
    pub(crate) fn execute_geometry_commands(
        &mut self,
        ctx: &egui::Context,
        commands: Vec<GeomCommand>,
    ) {
        for command in commands {
            match command {
                GeomCommand::SetOuterPosition(pos) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        pos[0], pos[1],
                    )));
                }
                GeomCommand::SetInnerSize(size) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        size[0], size[1],
                    )));
                }
                GeomCommand::SaveGeometry(geom) => {
                    self.sync.save_window_geometry(geom);
                }
                GeomCommand::ShowFrame => {
                    // 几何机只在相框隐藏时发本命令：核心按 !visible
                    // 分支显示，焦点标志不影响结果，照常采样递交。
                    let effects = self.core.handle(Intent::ToggleVisibilityRequested {
                        focused: frame_focused(ctx),
                    });
                    self.dispatch(ctx, effects);
                }
            }
        }
    }
    pub(crate) fn restore_default_geometry(&mut self, ctx: &egui::Context) {
        let monitor = ctx
            .input(|input| input.viewport().monitor_size)
            .map(|size| [size.x, size.y]);
        let commands = self.geometry.restore_default(
            monitor,
            self.core.frame_visible(),
            self.effective_insets(ctx.viewport_rect().width()),
            self.dock.mode.is_active(),
        );
        let requested_size = commands.iter().find_map(|command| match command {
            GeomCommand::SetInnerSize(size) => Some(*size),
            _ => None,
        });
        // 隐藏态恢复默认会触发 Effect::ShowFrame：抑制中间按旧尺寸执行的重排，
        // 统一在命令执行后以 requested_size 单次原子重排。
        self.dock.suppress_show_relayout = true;
        self.execute_geometry_commands(ctx, commands);
        self.dock.suppress_show_relayout = false;
        if self.dock.mode.is_active() && self.core.frame_visible() {
            self.relayout_edge_dock_own_monitor(
                ctx,
                requested_size,
                moe_frame::edge_dock::DockOrderMode::PreserveOrder,
            );
            self.dock.startup_applied = true;
            self.dock.append_on_startup = false;
        }
    }

    /// 按待生效的逻辑内尺寸（若有）推算本窗物理外框目标矩形；无待改尺寸时返回当前实际物理矩形。
    fn expected_dock_outer_rect(
        &self,
        ctx: &egui::Context,
        actual_rect: moe_frame::snap::WindowRect,
        expected_logical_inner: Option<[f32; 2]>,
    ) -> moe_frame::snap::WindowRect {
        let Some(logical_inner) = expected_logical_inner else {
            return actual_rect;
        };
        let dpi = super::snap_enum::own_dpi(self.hwnd);
        let scale = if dpi > 0 {
            dpi as f32 / 96.0
        } else {
            ctx.pixels_per_point().max(1.0)
        };
        // 直接用同期 Win32 GetWindowRect 与 GetClientRect 物理尺寸求非客户区边框差，
        // 避免跨高低 DPI 拖动时 egui inner_rect / pixels_per_point 滞后一帧算错 chrome。
        let chrome = super::snap_enum::client_size_physical(self.hwnd as u64).map_or(
            [0.0, 0.0],
            |[cw, ch]| {
                [
                    (actual_rect.width() - cw).max(0.0),
                    (actual_rect.height() - ch).max(0.0),
                ]
            },
        );
        let expected_size = [
            (logical_inner[0] * scale).round() + chrome[0],
            (logical_inner[1] * scale).round() + chrome[1],
        ];
        moe_frame::snap::WindowRect::from_pos_size(actual_rect.pos(), expected_size)
    }

    fn record_dock_resize_expectation(
        &mut self,
        ctx: &egui::Context,
        pre_size: [i32; 2],
        target_size: [i32; 2],
        has_requested_size: bool,
    ) {
        self.dock.last_outer_size = Some(target_size);
        if has_requested_size && target_size != pre_size {
            self.dock.pending_resize = Some(PendingDockResize {
                pre_size,
                deadline_ms: now_ms(ctx) + PENDING_DOCK_RESIZE_TIMEOUT_MS,
            });
        } else if !has_requested_size {
            self.dock.pending_resize = None;
        }
    }

    fn collect_dock_inputs(
        &self,
        filter: impl Fn(&super::snap_enum::EdgeDockWindow) -> bool,
    ) -> (
        Vec<moe_frame::edge_dock::DockFrameInput>,
        Vec<(u64, moe_frame::snap::WindowRect)>,
    ) {
        let app_dir = app_directory();
        let windows = super::snap_enum::visible_edge_dock_frames(app_dir.as_deref());
        let mut inputs = Vec::with_capacity(windows.len() + 1);
        let mut current_rects = Vec::with_capacity(windows.len() + 1);
        for win in windows {
            if !filter(&win) {
                continue;
            }
            inputs.push(moe_frame::edge_dock::DockFrameInput {
                id: win.hwnd,
                instance_number: win.instance_number,
                monitor: win.monitor,
                work_area: win.work_area,
                rect: win.rect,
                sort_rect: win.rect,
            });
            current_rects.push((win.hwnd, win.rect));
        }
        (inputs, current_rects)
    }

    /// 触发方原子重排本窗所在显示器的全部可见相框（ADR-0006）。
    pub(crate) fn relayout_edge_dock_own_monitor(
        &mut self,
        ctx: &egui::Context,
        expected_logical_inner: Option<[f32; 2]>,
        order: moe_frame::edge_dock::DockOrderMode,
    ) {
        self.relayout_edge_dock(ctx, true, expected_logical_inner, order);
    }

    /// 触发方原子重排全部当前托管可见相框的显示器（设置窗切换停靠方向时调用）。
    pub(crate) fn relayout_edge_dock_all_monitors(
        &mut self,
        ctx: &egui::Context,
        order: moe_frame::edge_dock::DockOrderMode,
    ) {
        self.relayout_edge_dock(ctx, false, None, order);
    }

    fn relayout_edge_dock(
        &mut self,
        ctx: &egui::Context,
        own_monitor_only: bool,
        expected_logical_inner: Option<[f32; 2]>,
        order: moe_frame::edge_dock::DockOrderMode,
    ) {
        if !self.dock.mode.is_active() || self.hwnd == 0 {
            return;
        }
        let own_id = self.hwnd as u64;
        let own_state = if self.core.frame_visible() {
            let Some(actual_rect) = super::snap_enum::partner_rect_physical(own_id) else {
                return;
            };
            let Some((own_monitor, own_work_area)) =
                super::snap_enum::monitor_and_work_area_physical(own_id)
            else {
                return;
            };
            let target_rect =
                self.expected_dock_outer_rect(ctx, actual_rect, expected_logical_inner);
            self.record_dock_resize_expectation(
                ctx,
                physical_outer_size(actual_rect),
                physical_outer_size(target_rect),
                expected_logical_inner.is_some(),
            );
            Some((actual_rect, target_rect, own_monitor, own_work_area))
        } else {
            if own_monitor_only {
                return;
            }
            None
        };

        let (mut inputs, mut current_rects) = self.collect_dock_inputs(|win| {
            if win.hwnd == own_id {
                return false;
            }
            !own_monitor_only
                || own_state.as_ref().is_some_and(|(_, _, own_monitor, _)| {
                    moe_frame::edge_dock::monitor_key_eq(win.monitor, *own_monitor)
                })
        });
        if let Some((actual_rect, target_rect, own_monitor, own_work_area)) = own_state {
            inputs.push(moe_frame::edge_dock::DockFrameInput {
                id: own_id,
                instance_number: self.instance_number,
                monitor: own_monitor,
                work_area: own_work_area,
                rect: target_rect,
                sort_rect: actual_rect,
            });
            current_rects.push((own_id, actual_rect));
        }
        commit_edge_dock_relayout(self.dock.mode, &inputs, &current_rects, order);
    }

    /// 消费正常完成的模态拖动/缩放手势：移动时按落点换序（跨屏时双屏同步重排），
    /// 缩放时以拖动前矩形保序；随后请求一帧重绘以便几何机观察新坐标并进入防抖落盘。
    fn handle_completed_edge_dock_gesture(
        &mut self,
        ctx: &egui::Context,
        outcome: super::snap_subclass::ModalGestureOutcome,
        requested_size: Option<[f32; 2]>,
    ) {
        if !self.dock.mode.is_active() || !self.core.frame_visible() || self.hwnd == 0 {
            return;
        }
        let own_id = self.hwnd as u64;
        let actual_rect =
            super::snap_enum::partner_rect_physical(own_id).unwrap_or(outcome.final_rect);
        let Some((target_monitor, target_work_area)) =
            super::snap_enum::monitor_and_work_area_physical(own_id).or_else(|| {
                let mon = super::snap_enum::monitor_rect_for_physical_rect(actual_rect)?;
                let work = super::snap_enum::work_area_for_physical_rect(actual_rect)?;
                Some((mon, work))
            })
        else {
            return;
        };
        let target_rect = self.expected_dock_outer_rect(ctx, actual_rect, requested_size);
        self.record_dock_resize_expectation(
            ctx,
            physical_outer_size(actual_rect),
            physical_outer_size(target_rect),
            requested_size.is_some(),
        );

        let source_monitor = outcome.source_monitor.unwrap_or(target_monitor);
        let (inputs, mut current_rects) = self.collect_dock_inputs(|win| {
            win.hwnd != own_id
                && (moe_frame::edge_dock::monitor_key_eq(win.monitor, target_monitor)
                    || moe_frame::edge_dock::monitor_key_eq(win.monitor, source_monitor))
        });
        current_rects.push((own_id, actual_rect));

        let gesture = moe_frame::edge_dock::GestureRelayoutInput {
            dragged_id: own_id,
            dragged_instance_number: self.instance_number,
            kind: outcome.kind,
            cancelled: false,
            start_rect: outcome.start_rect,
            final_rect: target_rect,
            source_monitor,
            target_monitor,
            target_work_area,
        };
        let placements =
            moe_frame::edge_dock::plan_gesture_relayout(self.dock.mode, &inputs, gesture);
        apply_dock_placements(&placements, &current_rects);
        ctx.request_repaint();
    }

    /// 排除本窗后立即原子重排同屏剩余可见相框（关闭隐藏与单扇退出前补位）。
    pub(crate) fn relayout_edge_dock_excluding_self(&self) {
        if !self.dock.mode.is_active() || self.hwnd == 0 {
            return;
        }
        let own_id = self.hwnd as u64;
        let Some(own_monitor) = super::snap_enum::monitor_rect_physical(own_id) else {
            return;
        };
        let (inputs, current_rects) = self.collect_dock_inputs(|win| {
            win.hwnd != own_id && moe_frame::edge_dock::monitor_key_eq(win.monitor, own_monitor)
        });
        commit_edge_dock_relayout(
            self.dock.mode,
            &inputs,
            &current_rects,
            moe_frame::edge_dock::DockOrderMode::PreserveOrder,
        );
    }
}

fn physical_outer_size(rect: moe_frame::snap::WindowRect) -> [i32; 2] {
    [rect.width().round() as i32, rect.height().round() as i32]
}

fn commit_edge_dock_relayout(
    dock: moe_frame::edge_dock::EdgeDock,
    inputs: &[moe_frame::edge_dock::DockFrameInput],
    current_rects: &[(u64, moe_frame::snap::WindowRect)],
    order: moe_frame::edge_dock::DockOrderMode,
) {
    if inputs.is_empty() {
        return;
    }
    let placements = moe_frame::edge_dock::solve_multi_frame(dock, inputs, order);
    apply_dock_placements(&placements, current_rects);
}

fn apply_dock_placements(
    placements: &[moe_frame::edge_dock::DockPlacement],
    current_rects: &[(u64, moe_frame::snap::WindowRect)],
) {
    let moves: Vec<(u64, moe_frame::snap::WindowRect)> = placements
        .iter()
        .filter_map(|placement| {
            let current = current_rects
                .iter()
                .find(|(id, _)| *id == placement.id)
                .map(|(_, rect)| *rect)?;
            let tx = placement.rect.left.round() as i32;
            let ty = placement.rect.top.round() as i32;
            let cx = current.left.round() as i32;
            let cy = current.top.round() as i32;
            if tx != cx || ty != cy {
                Some((placement.id, placement.rect))
            } else {
                None
            }
        })
        .collect();
    super::snap_enum::apply_edge_dock_placements(&moves);
}

/// 相框所在屏的工作区（逻辑坐标）：Win32 物理像素除以窗口 DPI 比例。
/// egui 只给屏尺寸，原点与任务栏扣除必须走 Win32。
#[cfg(windows)]
fn monitor_work_area(hwnd: isize, pixels_per_point: f32) -> Option<[f32; 4]> {
    use windows_sys::Win32::{
        Foundation::HWND,
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
    };
    if hwnd == 0 {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let scale = if pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let work = info.rcWork;
    Some([
        work.left as f32 / scale,
        work.top as f32 / scale,
        work.right as f32 / scale,
        work.bottom as f32 / scale,
    ])
}

/// 物理左键是否仍按着：原生拖动/缩放期间 egui 可能收不到指针状态，
/// 用它判断模态循环是否结束。
fn primary_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 }
}
