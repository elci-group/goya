//! DualShock 4, OpenOrbis SDL2 joystick layout. No scene-specific actions.
use crate::gamepad_caprichio::Profile;
pub const DEVICE: &str = "dualshock4";
pub const PROFILE: Profile = Profile {
    id: "ps4.openorbis.sdl2.ds4/1",
    buttons: [13, 14, 15, 16, 0, 1],
    prompts: ["Up", "Down", "Left", "Right", "Cross", "Circle"],
    axes: [0, 1],
    engage: 16000,
    release: 10000,
};
