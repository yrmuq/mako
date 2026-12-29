## Required Behavior

- Only stable packages enable the `stable` feature. Keep local builds isolated so they never read or replace a stable profile.

- Compare development builds against their stable base so the same stable version never appears as an update.
- Limit KWin scripting to work areas and fullscreen reports so the layer-shell tray can open independently.
- Retry KWin setup after a late Plasma login so Auto mode can become interactive without restarting the app.
- The tray plus and minus change live copies so editing the quick list leaves the scene alone.
- Keep Add open so users can choose several characters in succession.
- Preserve TOML comments and unknown settings so another version can still use them.
- Respect explicit KDE autostart opt-outs and the other package’s entry so a manual launch cannot undo a desktop choice.
- Preserve explicit tray animation opt-outs when upgrading so the panel stays still.
- Preserve the saved roster, installed character packs and scene when upgrading so custom characters remain available.
- Keep development profiles separate so testing cannot affect stable settings, archives or scene files.
- Re-register the tray item after Plasma restarts without opening Settings so background sessions stay quiet.
- Keep the pinned layer unchanged during settings-only interactions to avoid resetting its position.
- Default to manual update checks so the user chooses when to contact GitHub.
- Reserve the accent border for the selected settings tab so focus and selection stay distinct.
- On a Wayland session the process must not open an X11 display. Falling back to `XWayland` hides a broken native backend.
- On an X11 session the process must not connect to a Wayland socket.
- Keep the original Bear girl skeleton for ZIPs without `body` so custom drawings still fit when the built-in rig changes.
- Use the bundled animations for a ZIP without `anima` so a pack can supply just the drawings.
- Require visible artwork in a playable pose so the tray never counts a character drawn only in an unknown animation.
- A chibi zip without a `heart` name is ignored. The menu cannot list a pack that has no name.
- Bear girl walks and sits on the upper edge of the bottom taskbar. Use the same floor for both poses.
- Bear girl uses the same hand and leg artwork in every pose.
- General scales both axes together. Dev proportions scale each axis before in-air rotation.
- Pass pointer input through transparent chibi pixels on both display systems.
- Dragging pins the clicked point on the topmost visible body part. Gravity moves the rest of the pose around the pin, and the floor stops the body at contact.
- A knocked-down chibi can still strike others during flight or a skid. It becomes vulnerable to snowballs and body impacts once it finishes standing up.
- Keep the snowball thrower immune to knockback propagated from its own throw. A batted snowball belongs to the chibi that struck it with the bat.
- Auto mode passes clicks through on fullscreen monitors so other screens stay interactive.
- On Wayland, Auto mode also passes clicks through until KWin has identified the current output to avoid intercepting input during login.
- Use the rendered object’s screen for X11 input so rows on the far side of a monitor seam stay aligned.
- Both snowy seasons make the walls slippery. A chibi cannot reach the ceiling while the walls are slippery.
- The precipitation preference affects falling particles. Keep the seasonal ground objects and interactions available when precipitation is disabled.
- Restore the active roster on the floor, including an empty roster, so a restart never adds an unwanted clone.
- Carry winter objects and snowman progress across restarts in the same season so the scene survives a shutdown.
- Discard seasonal snow after February 28 even across a shutdown so it cannot carry over to another winter.
- Keep valid wall cargo attached to its original wall during repairs so removing one wall cannot move another wall’s load.
- Track each of the two shared snowmen separately. Only active sculpting advances its progress.
- Keep each sled ride on its starting output. Save the sled location and count only completed rides.
- Choose the fir and gift dates from the system date format, independently of the UI language.
- Keep the fir separate from the melting snow objects so a chibi can visibly discard it at the start of March.
- Save Dev visibility, window preferences, automatic update settings and scene proportions so they survive a restart.
- Keep preview dates and triggered events temporary so they cannot replace the ordinary scene.
- Copy the ordinary roster into each new preview so the user can test the same characters independently.
- Leave saved props out of a new preview so tests start with a clean scene.
- Start a preview automatically when triggering a Dev event to protect the saved roster.
- Restore the ordinary scene when hiding Dev or returning to the system date so test events cannot remove saved clones.
- Unlock Bob globally even in a preview so a discovery survives closing the preview.
- Add the dropped Bob clone to the active scene only so the quick list remains independent.
- Return a character to Add with the red cross so removing a shortcut preserves all copies.
- Require confirmation from the trash icon in Add before uninstalling a ZIP because uninstall removes every live and saved copy.
- Keep built-in packs installed so the fallback artwork stays available.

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
