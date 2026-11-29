# Authored static Android layout fixture

This original fixture contains a horizontal 7:3 LinearLayout and a nested
vertical 1:3 LinearLayout. It has literal text and no application code.
It inherits the workspace's MIT OR Apache-2.0 licensing.

Build with a local Android SDK (no Gradle, downloads or application execution):

```sh
bank /tmp/injerto-layout-fixture -d
"$ANDROID_HOME/build-tools/34.0.0/aapt2" compile --dir crates/goya-injerto/tests/fixtures/layout-demo/res -o /tmp/injerto-layout-fixture/resources.zip
"$ANDROID_HOME/build-tools/34.0.0/aapt2" link -I "$ANDROID_HOME/platforms/android-35/android.jar" --manifest crates/goya-injerto/tests/fixtures/layout-demo/AndroidManifest.xml -o /tmp/injerto-layout-fixture/demo.apk /tmp/injerto-layout-fixture/resources.zip
cargo run --offline -p goya-injerto -- preview-layout /tmp/injerto-layout-fixture/demo.apk --layout res/layout/main.xml --output /tmp/injerto-layout-fixture/preview
```

Use a new output directory each time. Generated APKs are temporary and are not
checked in. The opt-in `aapt2_cli_round_trip` test automates the build and checks
geometry, exact scene admission, hashes, determinism and refusal behavior.
