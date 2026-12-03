//! The keymap options that the user's input settings select.

use crownos_config::schema::input::Input;
use smithay::input::keyboard::XkbConfig;

const SWAP_CAPS_AND_ESC_OPTION: &str = "caps:swapescape";
/// Both sides: the left Super and Control keys, and the right ones.
const SWAP_CTRL_AND_SUPER_OPTIONS: [&str; 2] = ["ctrl:swap_lwin_lctl", "ctrl:swap_rwin_rctl"];

/// The swaps live in the keymap, not in a keycode rewrite: the keymap that
/// clients receive then agrees with the key events, the Caps Lock LED follows
/// the key that locks, and the desktop's shortcuts follow the swapped keys.
pub fn xkb_config(input: &Input) -> XkbConfig<'static> {
    let options = xkb_options(input.swap_caps_and_esc, input.swap_ctrl_and_super);
    XkbConfig {
        options: (!options.is_empty()).then(|| options.join(",")),
        ..Default::default()
    }
}

fn xkb_options(swap_caps_and_esc: bool, swap_ctrl_and_super: bool) -> Vec<&'static str> {
    let mut options = Vec::new();
    if swap_caps_and_esc {
        options.push(SWAP_CAPS_AND_ESC_OPTION);
    }
    if swap_ctrl_and_super {
        options.extend(SWAP_CTRL_AND_SUPER_OPTIONS);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_swap_selects_its_options() {
        assert_eq!(xkb_options(true, false), ["caps:swapescape"]);
        assert_eq!(
            xkb_options(true, true),
            [
                "caps:swapescape",
                "ctrl:swap_lwin_lctl",
                "ctrl:swap_rwin_rctl"
            ]
        );
    }

    #[test]
    fn no_swap_selects_no_option() {
        assert!(xkb_options(false, false).is_empty());
    }
}
