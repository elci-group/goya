# Gamepad support for Goya scenes

Every Paella build of a PS4 scene runs the gamepad check during S03 for both
`--format bundle` and `--format pkg`. Native control programs and host builds
keep their existing paths. The source language and POLLO-SCENE/1 remain
unchanged. Give each button a unique stable name. Write the application
against actions and names, keeping physical controls in the target profile.

## Contract

`goya-caprichios/src/gamepad_caprichio.rs` implements a menu profile of
`goya.devices.input.gamepad.v1`. Its ordered actions are Up, Down, Left,
Right, Activate and Cancel. The four direction slots agree with the Pollo
bundle. Visual-only scenes are valid with no initial focus. Interactive scenes
must have an initial target, nonempty in-bounds rectangles, and a rendered
difference between each focused state and the unfocused frame. This pixel
test detects invisible rings but cannot establish adequate contrast or
legibility on a TV.

The compiler preserves Goya's navigation graph. Two traversals from initial
focus, one with the edges reversed, establish a path to every button and
back. Missing directions at boundaries are valid. A directional trap fails
before native compilation. The diagnostic names the target. Move or resize
the affected controls in the scene and check their focused rendering.
The inner 90% TV area and minimum target dimension of 1/24 of display
height are advisory design defaults. They are not platform requirements.

## Target policy

The first backend is OpenOrbis SDL2 with the DS4 recipe in
`goya-caprichios/src/ds4_caprichio.rs`. Paella emits the C/C++ header
`evidence/goya_gamepad.h` and compiles that same adapter into Pollo. Use
`goya_prompts` when drawing control hints. The evidence file
`evidence/gamepad.json` records the profile, bindings, thresholds, initial
focus, named graph, advisories and adapter digest. Both files are hashed as
build inputs. Comparison of plans excludes build time and local paths.
Set SOURCE_DATE_EPOCH for reproducible package timestamps.

One SDL joystick owns input. Events from other instances are ignored.
Disconnect clears held state, retains scene focus and allows another
device to take over. Direction buttons, hat and stick share a held mask.
The stick engages at 16000 and releases at 10000. A held action fires once
until released. Up, Down, Left, Right is the diagonal hat priority. Cross
activates and Circle cancels. No touchpad, haptics, simultaneous multiplayer
or repeat timer is implied. In pollo-static/1 activation and cancellation
produce traces. A native consumer such as VVF can dispatch these actions to
its own engine. Arbitrary scene interactions remain outside this profile.

## Another device

Keep the named actions, graph tests and application handlers. Supply a
versioned layout with the backend's actual button indices, prompt names,
axes and thresholds. Select it explicitly in that target's compiler adapter.
Use a native event adapter if the target does not expose the same SDL
events. Never select a DS4 mapping just because a device has two sticks.
Test input ownership, reconnect, menu traversal, reversed confirm/cancel,
stick drift, and prompt agreement on each supported backend. Remote Play
clients may present the host's controller interface. This does not establish
native deployment support for a streaming client.

## Regression checks

Run these from the Goya workspace.

```sh
cargo test -p goya-caprichios --lib gamepad_caprichio
cargo test -p paella --tests
cargo test -p paella --tests -- --ignored --test-threads=1
```

The final command needs the pinned OpenOrbis tools. Hardware testing is a
separate step. Confirm that each focus state is distinguishable at viewing
distance, every action matches its prompt, a held control never double fires,
and a replacement controller can return to the first button.
