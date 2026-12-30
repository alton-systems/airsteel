// SPDX-License-Identifier: GPL-3.0-or-later
const { app, BrowserWindow, Menu } = require("electron");
const path = require("node:path");

Menu.setApplicationMenu(null);
app.whenReady().then(() => {
  const window = new BrowserWindow({
    width: 1280,
    height: 800,
    useContentSize: true,
    frame: false,
    title: "spike-electron",
    backgroundColor: "#0a0f14",
  });
  // The page's own title would replace it, and bench.sh looks for this one.
  window.on("page-title-updated", (event) => event.preventDefault());
  window.loadFile(path.join(__dirname, "dist/index.html"));
});
app.on("window-all-closed", () => app.quit());
