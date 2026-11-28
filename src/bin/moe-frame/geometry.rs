//! 窗口几何：拖动改尺寸与恢复默认。

use super::*;

impl FrameApp {
    /// 返回本帧发出的内尺寸请求；调用者不能把请求视为已经落地。
    pub(crate) fn update_window_geometry(&mut self, ctx: &egui::Context) -> Option<[f32; 2]> {
        let pixels_per_point = ctx.pixels_per_point();
        let completed_gesture = super::snap_subclass::take_completed_gesture();
        // 原生移动手势结束（模态循环已退出、主键已抬起）的这一帧：
        // 清手势旗标，让本帧观察的 pointer_down 如实为假，几何机据
        // 此在松手帧做既有重校正。拖动中的窗口吸附已由 WM_MOVING
        // 子类化层在拖动过程中实时完成（工单 05），几何机不再有
        // 松手吸附路径；松手位置以实际观察为准、防抖落盘照旧。
        if self.native_gesture == Some(NativeGesture::Move) && !primary_button_down() {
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
        if moe_frame::edge_dock::effective_window_snap(self.window_snap, self.edge_dock)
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
        let native_gesture = self.native_gesture.is_some();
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
                    pointer_down: input.pointer.any_down() || native_gesture,
                    work_area: monitor_work_area(self.hwnd, pixels_per_point),
                    frame_visible: self.core.frame_visible(),
                    now_secs: input.time,
                    // 生效内距（工单 03：自定义相框图按当前内宽缩放，
                    // 回退时按内置）；内宽取不到时按系数 1 处理。
                    insets: self.effective_insets(
                        viewport.inner_rect.map(|rect| rect.width()).unwrap_or(0.0),
                    ),
                    snap_anchor: self.snap_anchor.clone(),
                    edge_dock_active: self.edge_dock.is_active(),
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
        if native_gesture && !primary_button_down() {
            self.native_gesture = None;
        }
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
        if self.edge_dock.is_active() && self.core.frame_visible() && self.hwnd != 0 {
            if let Some(outcome) = completed_gesture {
                self.handle_completed_edge_dock_gesture(ctx, outcome, requested_size);
                self.edge_dock_startup_applied = true;
                self.edge_dock_append_on_startup = false;
            } else if requested_size.is_some() || !self.edge_dock_startup_applied {
                let order = if self.edge_dock_startup_applied {
                    moe_frame::edge_dock::DockOrderMode::PreserveOrder
                } else if self.edge_dock_append_on_startup {
                    moe_frame::edge_dock::DockOrderMode::AppendEnd {
                        appended_id: self.hwnd as u64,
                    }
                } else {
                    moe_frame::edge_dock::DockOrderMode::ByPosition
                };
                self.relayout_edge_dock_own_monitor(ctx, requested_size, order);
                self.edge_dock_startup_applied = true;
                self.edge_dock_append_on_startup = false;
            } else if !observation.pointer_down {
                if let Some(actual_rect) = super::snap_enum::partner_rect_physical(self.hwnd as u64)
                {
                    let actual_size = [
                        actual_rect.width().round() as i32,
                        actual_rect.height().round() as i32,
                    ];
                    let waiting_resize =
                        self.pending_dock_resize
                            .is_some_and(|(pre_size, deadline)| {
                                actual_size == pre_size && now_ms(ctx) < deadline
                            });
                    if !waiting_resize {
                        self.pending_dock_resize = None;
                        if self.last_dock_outer_size != Some(actual_size) {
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
            self.edge_dock.is_active(),
        );
        let requested_size = commands.iter().find_map(|command| match command {
            GeomCommand::SetInnerSize(size) => Some(*size),
            _ => None,
        });
        self.execute_geometry_commands(ctx, commands);
        if self.edge_dock.is_active() && self.core.frame_visible() {
            self.relayout_edge_dock_own_monitor(
                ctx,
                requested_size,
                moe_frame::edge_dock::DockOrderMode::PreserveOrder,
            );
            self.edge_dock_startup_applied = true;
            self.edge_dock_append_on_startup = false;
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
        let chrome = ctx
            .input(|input| input.viewport().inner_rect)
            .map_or([0.0, 0.0], |inner| {
                [
                    (actual_rect.width() - (inner.width() * scale).round()).max(0.0),
                    (actual_rect.height() - (inner.height() * scale).round()).max(0.0),
                ]
            });
        let expected_size = [
            (logical_inner[0] * scale).round() + chrome[0],
            (logical_inner[1] * scale).round() + chrome[1],
        ];
        moe_frame::snap::WindowRect::from_pos_size(actual_rect.pos(), expected_size)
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
        if !self.edge_dock.is_active() || self.hwnd == 0 {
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
            let pre_size = [
                actual_rect.width().round() as i32,
                actual_rect.height().round() as i32,
            ];
            let target_size = [
                target_rect.width().round() as i32,
                target_rect.height().round() as i32,
            ];
            self.last_dock_outer_size = Some(target_size);
            if expected_logical_inner.is_some() && target_size != pre_size {
                self.pending_dock_resize = Some((pre_size, now_ms(ctx) + 250));
            } else if expected_logical_inner.is_none() {
                self.pending_dock_resize = None;
            }
            Some((actual_rect, target_rect, own_monitor, own_work_area))
        } else {
            if own_monitor_only {
                return;
            }
            None
        };

        let app_dir = app_directory();
        let windows = super::snap_enum::visible_edge_dock_frames(app_dir.as_deref());
        let mut inputs = Vec::with_capacity(windows.len() + 1);
        let mut current_rects = Vec::with_capacity(windows.len() + 1);
        let mut seen_self = false;

        for win in windows {
            if own_monitor_only
                && own_state.as_ref().is_some_and(|(_, _, own_monitor, _)| {
                    !same_monitor_rect(win.monitor, *own_monitor)
                })
            {
                continue;
            }
            if win.hwnd == own_id {
                seen_self = true;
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
            } else {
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
        }
        if !seen_self {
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
        }
        commit_edge_dock_relayout(self.edge_dock, &inputs, &current_rects, order);
    }

    /// 消费正常完成的模态拖动/缩放手势：移动时按落点换序（跨屏时双屏同步重排），
    /// 缩放时以拖动前矩形保序；随后请求一帧重绘以便几何机观察新坐标并进入防抖落盘。
    fn handle_completed_edge_dock_gesture(
        &mut self,
        ctx: &egui::Context,
        outcome: super::snap_subclass::ModalGestureOutcome,
        requested_size: Option<[f32; 2]>,
    ) {
        if !self.edge_dock.is_active() || !self.core.frame_visible() || self.hwnd == 0 {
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
        let pre_size = [
            actual_rect.width().round() as i32,
            actual_rect.height().round() as i32,
        ];
        let target_size = [
            target_rect.width().round() as i32,
            target_rect.height().round() as i32,
        ];
        self.last_dock_outer_size = Some(target_size);
        if requested_size.is_some() && target_size != pre_size {
            self.pending_dock_resize = Some((pre_size, now_ms(ctx) + 250));
        } else if requested_size.is_none() {
            self.pending_dock_resize = None;
        }

        let source_monitor = outcome.source_monitor.unwrap_or(target_monitor);
        let app_dir = app_directory();
        let windows = super::snap_enum::visible_edge_dock_frames(app_dir.as_deref());
        let mut inputs = Vec::with_capacity(windows.len() + 1);
        let mut current_rects = Vec::with_capacity(windows.len() + 1);
        for win in windows {
            if win.hwnd == own_id {
                continue;
            }
            if !same_monitor_rect(win.monitor, target_monitor)
                && !same_monitor_rect(win.monitor, source_monitor)
            {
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
            moe_frame::edge_dock::plan_gesture_relayout(self.edge_dock, &inputs, gesture);
        apply_dock_placements(&placements, &current_rects);
        ctx.request_repaint();
    }

    /// 排除本窗后立即原子重排同屏剩余可见相框（关闭隐藏与单扇退出前补位）。
    pub(crate) fn relayout_edge_dock_excluding_self(&self) {
        if !self.edge_dock.is_active() || self.hwnd == 0 {
            return;
        }
        let own_id = self.hwnd as u64;
        let Some(own_monitor) = super::snap_enum::monitor_rect_physical(own_id) else {
            return;
        };
        let app_dir = app_directory();
        let windows = super::snap_enum::visible_edge_dock_frames(app_dir.as_deref());
        let mut inputs = Vec::with_capacity(windows.len());
        let mut current_rects = Vec::with_capacity(windows.len());
        for win in windows {
            if win.hwnd == own_id || !same_monitor_rect(win.monitor, own_monitor) {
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
        commit_edge_dock_relayout(
            self.edge_dock,
            &inputs,
            &current_rects,
            moe_frame::edge_dock::DockOrderMode::PreserveOrder,
        );
    }
}

fn same_monitor_rect(a: moe_frame::snap::WindowRect, b: moe_frame::snap::WindowRect) -> bool {
    a.left.to_bits() == b.left.to_bits()
        && a.top.to_bits() == b.top.to_bits()
        && a.right.to_bits() == b.right.to_bits()
        && a.bottom.to_bits() == b.bottom.to_bits()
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
