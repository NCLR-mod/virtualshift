//! 虚拟 Shift 键 — NCLR WASM 模组（2da1c007 世代构建）。
//!
//! 在所有容器界面（玩家背包、工作台、箱子、熔炉等，以及创造背包）右侧
//! 顶部显示一个紧凑的 "Shift" 按钮：
//!   * 点击按钮切换 Shift 状态；开启时按钮为绿色高亮。
//!   * 开启后点击任意槽位 = 原版 Shift + 左键（MenuClick::QuickMove）：
//!     在背包里快速移动物品，在工作台里一键合成/全部合成；箱子、熔炉等
//!     容器同样快速转移。
//!   * 关闭界面自动复位为关闭状态。

use std::sync::{Mutex, MutexGuard};

use mod_api::{
    ClientHost, ContainerMouseInput, ContainerMouseInputPreEvent, Flow, Hooks, MenuClick,
    ScreenClosingEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenRenderPostEvent, ScreenView,
};

const BUTTON_W: f32 = 40.0;
/// 14 像素高，放在面板标题栏右侧：位于任何容器第一行槽位（y=18）上方，
/// 不遮挡创造物品目录和箱子、熔炉等界面的槽位。
const BUTTON_H: f32 = 14.0;
const MARGIN_RIGHT: f32 = 4.0;
const MARGIN_TOP: f32 = 2.0;

struct State {
    shift_on: bool,
    button_rect: Option<[f32; 4]>,
    swallow_release: bool,
}

const INIT: State = State {
    shift_on: false,
    button_rect: None,
    swallow_release: false,
};

static STATE: Mutex<State> = Mutex::new(INIT);

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// 所有容器界面都画按钮：普通容器/工作站报告 `inventory`，创造背包报告
/// `creative`；其它界面（暂停、设置、标题等）不显示。
fn shows_button(screen: &ScreenView<'_>) -> bool {
    screen.id == "inventory" || screen.id == "creative"
}

fn button_rect(panel: [f32; 4]) -> [f32; 4] {
    [
        panel[0] + panel[2] - BUTTON_W - MARGIN_RIGHT,
        panel[1] + MARGIN_TOP,
        BUTTON_W,
        BUTTON_H,
    ]
}

fn contains(rect: [f32; 4], x: f32, y: f32) -> bool {
    x >= rect[0] && x < rect[0] + rect[2] && y >= rect[1] && y < rect[1] + rect[3]
}

#[derive(Default)]
struct VirtualShift;

#[mod_api::horizon_mod]
impl Hooks for VirtualShift {
    fn screen_render_post(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !shows_button(event.screen) {
            let mut st = lock();
            st.button_rect = None;
            st.swallow_release = false;
            st.shift_on = false;
            return;
        }

        let rect = button_rect(event.screen.rect);
        let shift_on = {
            let mut st = lock();
            st.button_rect = Some(rect);
            st.shift_on
        };
        let mouse = event.screen.mouse;
        let hovered = contains(rect, mouse[0], mouse[1]);

        let (border, fill, text) = if shift_on {
            if hovered {
                (0xFFFFFFFF, 0xF047A85C, 0xFFFFFFFF)
            } else {
                (0xFFE7F5EA, 0xE02F8A4C, 0xFFFFFFFF)
            }
        } else if hovered {
            (0xFFFFFFFF, 0xE0505050, 0xFFFFFFFF)
        } else {
            (0xFF8D8D8D, 0xCC2B2B2B, 0xFFE6E6E6)
        };

        event.draw.fill(rect, border);
        event.draw.fill(
            [rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0],
            fill,
        );
        if shift_on {
            // 顶部细高光，表示 Shift 已开启。
            event
                .draw
                .fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, 2.0], 0x80FFFFFF);
        }
        let label = "Shift";
        let width = event.draw.text_width(label);
        event.draw.text(
            label,
            [
                rect[0] + (rect[2] - width) / 2.0,
                rect[1] + (rect[3] - 8.0) / 2.0,
            ],
            text,
            true,
        );
    }

    /// 普通容器（背包、工作台、箱子、熔炉、漏斗、酿造台、铁砧、商人、
    /// 信标、马匹等所有非创造容器界面）：拦截真实鼠标/触摸输入。
    fn container_mouse_input_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ContainerMouseInputPreEvent,
    ) -> Flow {
        enum Action {
            Pass,
            Swallow,
            QuickMove(usize),
        }

        let action = {
            let mut st = lock();
            let Some(rect) = st.button_rect else {
                return Flow::Continue;
            };
            match event.input {
                ContainerMouseInput::Button {
                    button: 0,
                    pressed: true,
                } => {
                    let cursor = host.cursor();
                    if contains(rect, cursor[0], cursor[1]) {
                        st.shift_on = !st.shift_on;
                        st.swallow_release = true;
                        Action::Swallow
                    } else if st.shift_on {
                        match event.menu.hovered_slot(host) {
                            Some(slot) => Action::QuickMove(slot),
                            None => Action::Pass,
                        }
                    } else {
                        Action::Pass
                    }
                }
                ContainerMouseInput::Button {
                    button: 0,
                    pressed: false,
                } if st.swallow_release => {
                    st.swallow_release = false;
                    Action::Swallow
                }
                ContainerMouseInput::Drag { button: 0, .. } if st.swallow_release => Action::Swallow,
                _ => Action::Pass,
            }
        };

        match action {
            Action::Pass => Flow::Continue,
            Action::Swallow => Flow::Cancel,
            Action::QuickMove(slot) => {
                if event
                    .menu
                    .click(host, &[MenuClick::QuickMove { slot }])
                {
                    lock().swallow_release = true;
                    Flow::Cancel
                } else {
                    Flow::Continue
                }
            }
        }
    }

    /// 创造背包不经过 `container_mouse_input_pre`（该钩子只覆盖非创造容器），
    /// 用屏幕鼠标 Pre 钩子处理按钮本身的按下/抬起，保证创造背包里按钮同样可显示、可切换。
    fn screen_mouse_button_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "creative" || event.button != 0 {
            return Flow::Continue;
        }
        let mut st = lock();
        let Some(rect) = st.button_rect else {
            return Flow::Continue;
        };
        let mouse = event.screen.mouse;
        if contains(rect, mouse[0], mouse[1]) {
            st.shift_on = !st.shift_on;
            st.swallow_release = true;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_released_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "creative" || event.button != 0 {
            return Flow::Continue;
        }
        let mut st = lock();
        if st.swallow_release {
            st.swallow_release = false;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        let mut st = lock();
        st.shift_on = false;
        st.button_rect = None;
        st.swallow_release = false;
    }
}