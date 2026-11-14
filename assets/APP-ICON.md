# Application icon

Source: `fantasy-original/tavern-emblem.png`, the original crowned tankard illustration.

`tavern.ico` contains transparent PNG representations at 16, 24, 32, 48,
64, 128 and 256 pixels, resized from the source with high-quality bicubic
interpolation. No background is added.

`build.rs` embeds the ICO in Windows executables through `app.rc`.
The main egui viewport also uses the source PNG for its window/taskbar icon.
Desktop shortcuts can use the embedded icon at executable index 0.
