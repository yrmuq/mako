// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

let lastFullscreenOutputs;

function reportFullscreen() {
    const active = new Map();
    for (const output of (workspace.screens || [])) {
        const name = String(output.name || "");
        const { x, y, height } = output.geometry;
        const desktop = workspace.currentDesktopForScreen
            ? workspace.currentDesktopForScreen(output) : workspace.currentDesktop;
        const area = workspace.clientArea(KWin.MaximizeArea, output, desktop);
        const bottom = Math.max(0, Math.round(y + height - area.y - area.height));
        active.set(name || x + "," + y, { name, x, y, bottom, fullscreen: false });
    }
    for (const window of workspace.windowList()) {
        if (!window.fullScreen || window.minimized || window.hidden || !window.output) { continue; }
        const output = window.output;
        const desktop = workspace.currentDesktopForScreen
            ? workspace.currentDesktopForScreen(output) : workspace.currentDesktop;
        if (window.desktops && window.desktops.length && !Array.from(window.desktops).includes(desktop)) { continue; }
        if (window.activities && window.activities.length && !Array.from(window.activities).includes(workspace.currentActivity)) { continue; }
        if (window.hiddenByShowDesktop) { continue; }
        const name = String(output.name || "");
        const { x, y } = output.geometry;
        const key = name || x + "," + y;
        const info = active.get(key) || { name, x, y, bottom: 0 };
        info.fullscreen = true;
        active.set(key, info);
    }
    const activeJson = JSON.stringify(Array.from(active.keys()).sort().map((key) => active.get(key)));
    if (activeJson !== lastFullscreenOutputs) {
        lastFullscreenOutputs = activeJson;
        callDBus(makoReadyBus, "/mako/Placer", "io.github.yrmuq.mako.Placer", "Fullscreen", activeJson);
    }
}

function watchWindow(window) {
    if (window.dock) { window.frameGeometryChanged.connect(reportFullscreen); }
    window.fullScreenChanged.connect(reportFullscreen);
    window.outputChanged.connect(reportFullscreen);
    window.minimizedChanged.connect(reportFullscreen);
    window.desktopsChanged.connect(reportFullscreen);
    window.activitiesChanged.connect(reportFullscreen);
    window.hiddenChanged.connect(reportFullscreen);
    if (window.hiddenByShowDesktopChanged) { window.hiddenByShowDesktopChanged.connect(reportFullscreen); }
}

workspace.windowAdded.connect((window) => {
    watchWindow(window);
    reportFullscreen();
});
workspace.windowRemoved.connect(reportFullscreen);
workspace.currentDesktopChanged.connect(reportFullscreen);
if (workspace.currentActivityChanged) { workspace.currentActivityChanged.connect(reportFullscreen); }
if (workspace.screensChanged) { workspace.screensChanged.connect(reportFullscreen); }
if (workspace.clientAreaChanged) { workspace.clientAreaChanged.connect(reportFullscreen); }
workspace.windowList().forEach(watchWindow);
reportFullscreen();
callDBus(makoReadyBus, "/mako/Placer", "io.github.yrmuq.mako.Placer", "Ready");
