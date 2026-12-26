## Required Behavior

- Compare development builds against their stable base so the same stable version never appears as an update.

- Use KWin only for work area and fullscreen reports. The tray uses its own layer-shell surface and the scene keeps a separate input region.
- The tray plus and minus change live copies. The Chibis controls change the quick list independently. Keep Add open for repeated selection.
- Preserve the existing TOML preferences, installed ZIPs and saved scene on upgrade. Preserve explicit opt-outs from KDE autostart and tray animation.
- Wait for the StatusNotifier watcher to return after Plasma restarts. Re-register the tray item without opening Settings. Keep the pinned layer unchanged during settings-only interactions.
- Use manual update checks by default and reserve the accent border for the selected settings tab.

- On a Wayland session the process must not open an X11 display. Falling back to `XWayland` hides a broken native backend.
- On an X11 session the process must not connect to a Wayland socket.
- Keep the original Bear girl skeleton for chibi ZIPs without `body` so custom drawings still fit. Changes to the built-in Bear girl rig belong in `resources/bear-girl/builtin-body`. A ZIP without `anima` uses the bundled animations.
- A chibi zip without a `heart` name is ignored. The menu cannot list a pack that has no name.
- Bear girl walks and sits on the upper edge of the bottom taskbar. Use the same floor for both poses.
- Bear girl uses the same hand and leg artwork in every pose.
- General scales both axes together. Dev proportions scale each axis before in-air rotation.
- Pass pointer input through transparent chibi pixels on both display systems.
- Dragging pins the clicked point on the topmost visible body part. Gravity moves the rest of the pose around the pin, and the floor stops the body at contact.
- A knocked-down chibi can still strike others during flight or a skid. It becomes vulnerable to snowballs and body impacts once it finishes standing up.
- Keep the snowball thrower immune to knockback propagated from its own throw. A batted snowball belongs to the chibi that struck it with the bat.
- Auto mode passes pointer input through the scene only on the monitor showing a fullscreen window. Other monitors remain interactive.
- Both snowy seasons make the walls slippery. A chibi cannot reach the ceiling while the walls are slippery.
- The precipitation preference affects falling particles. Keep the seasonal ground objects and interactions available when precipitation is disabled.
- Restore the active chibi roster on the floor, including an empty roster. Carry ground snow objects and snowman progress between launches in the same snow season and discard them after February 28, even if mako was closed.
- Track each of the two shared snowmen separately. Only active sculpting advances its progress.
- Keep each sled ride on its starting output. Save the sled location and count only completed rides.
- Choose the fir and gift dates from the system date format, independently of the UI language.
- Keep the fir separate from the melting snow objects so a chibi can visibly discard it at the start of March.
- Persist the Dev tab visibility only. Starting a Dev event automatically enables the temporary scene. Hiding Dev restores the ordinary scene so test events cannot remove saved clones.
- The Dev date uses a separate temporary scene. Restore the ordinary scene when returning to the system date and keep its props and roster out of the test scene.
- Bob’s discovery unlocks him globally, including when the UFO appears in the Dev test scene. The dropped clone belongs to the active scene and the quick-panel list remains independent.
- The red cross in Chibis only returns a character to Add. Only the trash icon in Add can uninstall a custom ZIP after confirmation, removing every live and saved copy. Keep built-in packs installed.

## External Compatibility Constraints

- Preserve the Flatpak app ID, stable branch, remote name and signed history so installed copies can update in place. Installations using the previous signing key need a one-time reinstall.

- KWin Wayland placement uses `zwlr_layer_shell_v1`. A normal toplevel is stacked and focused like an application window, so the pet cannot use one.
- Keep the AppImage font libraries on the host so Fontconfig reads configuration files from the same distribution and version.
- KWin drops the Wayland client if a layer-shell buffer does not match the size from the latest configure and the output scale. Size the buffer from that pair.
- KWin drops the Wayland client if the layer surface moves while a pointer button is held. Keep one anchored surface, move the drawing inside it, and limit pointer input to the pet.

## Compatibility Workarounds

- Use the Settings portal for live color changes. Flatpak may keep an old file after Plasma replaces kdeglobals. Keep the file fallback until all supported desktops expose a portal preference.
- KWin reads the workspace script outside Flatpak. Use the app cache until the first output report because the runtime directory can have a different host path. Retain this until both processes can share the same runtime path.
- Keep the iced text clipping, Wayland resize and alpha patches until upstream reliably handles partial menu redraws and transparent panels.
