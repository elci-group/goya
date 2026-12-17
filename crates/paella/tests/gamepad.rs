//! Exercise the emitted header without a PS4, SDL installation or controller.
use paella::{
    bundle::{Bundle, NONE},
    gamepad,
};
use std::{fs, path::Path, process::Command};

#[test]
fn generated_adapter_replays_events() {
    let b = Bundle {
        width: 1920,
        height: 1080,
        ops: vec![],
        sprites: vec![],
        buttons: vec![],
        initial_focus: NONE,
    };
    let out = gamepad::lower_ps4(&b, &[]).unwrap();
    assert_eq!(out.evidence, gamepad::lower_ps4(&b, &[]).unwrap().evidence);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gamepad");
    fs::create_dir_all(dir.join("SDL2")).unwrap();
    fs::write(dir.join("goya_gamepad.h"), out.header).unwrap();
    fs::write(
        dir.join("SDL2/SDL.h"),
        r#"
#include <stddef.h>
enum {SDL_JOYDEVICEADDED,SDL_JOYDEVICEREMOVED,SDL_JOYBUTTONDOWN,SDL_JOYBUTTONUP,
      SDL_JOYAXISMOTION,SDL_JOYHATMOTION};
enum {SDL_HAT_UP=1,SDL_HAT_RIGHT=2,SDL_HAT_DOWN=4,SDL_HAT_LEFT=8};
typedef int SDL_Joystick, SDL_JoystickID;
struct SDL_Event {
 int type;
 struct {int which,button;} jbutton;
 struct {int which,axis,value;} jaxis;
 struct {int which,hat,value;} jhat;
 struct {int which;} jdevice;
};
int device=42;
int SDL_NumJoysticks(){return device!=0;}
int* SDL_JoystickOpen(int){return &device;}
int SDL_JoystickInstanceID(int *p){return *p;}
void SDL_JoystickClose(int*){}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("replay.cpp"),
        r#"
#include "goya_gamepad.h"
#include <cassert>
int main(){
 GoyaPad p{}; goya_connect(&p);
 SDL_Event e{};
 auto input=[&](){return goya_input(&p,&e);};
 e.type=SDL_JOYBUTTONDOWN;e.jbutton={99,0};assert(input()==GOYA_IDLE);
 e.jbutton={42,0};assert(input()==GOYA_ACTIVATE);assert(input()==GOYA_IDLE);
 e.type=SDL_JOYBUTTONUP;assert(input()==GOYA_IDLE);
 e.type=SDL_JOYBUTTONDOWN;e.jbutton.button=1;assert(input()==GOYA_CANCEL);
 e.jbutton.button=13;assert(input()==GOYA_UP);
 e.type=SDL_JOYHATMOTION;e.jhat={42,0,SDL_HAT_UP};assert(input()==GOYA_IDLE);
 e.type=SDL_JOYAXISMOTION;e.jaxis={42,0,15999};assert(input()==GOYA_IDLE);
 e.jaxis.value=16000;assert(input()==GOYA_RIGHT);
 e.jaxis.value=14000;assert(input()==GOYA_IDLE);
 e.jaxis.value=17000;assert(input()==GOYA_IDLE);
 e.jaxis.value=9999;assert(input()==GOYA_IDLE);
 e.jaxis.value=-32000;assert(input()==GOYA_LEFT);
 e.type=SDL_JOYDEVICEREMOVED;e.jdevice.which=42;
 assert(input()==GOYA_IDLE);assert(!goya_held(&p));
 e.type=SDL_JOYBUTTONDOWN;e.jbutton.button=0;assert(input()==GOYA_ACTIVATE);
}
"#,
    )
    .unwrap();
    assert!(Command::new("g++")
        .current_dir(&dir)
        .args(["-std=c++17", "-I.", "replay.cpp", "-o", "replay"])
        .status()
        .unwrap()
        .success());
    assert!(Command::new(dir.join("replay")).status().unwrap().success());
}
