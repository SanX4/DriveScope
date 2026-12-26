/* The key under which a volume's scan settings and scan history are stored: the volume's identity, not its drive letter,
   so a removable drive that is assigned another letter keeps its own entries. (The settings themselves are read and
   written by the Rust side, crates/drivescope-tauri/src/settings.rs; test/vectors/settings.json keeps the two in step.) */
(() => {
const settingsKey = drive => drive.serial ? 'vol:' + String(drive.serial).toUpperCase() : drive.root;
if (typeof module !== 'undefined') module.exports = {settingsKey};
else window.driveSettings = {settingsKey};
})();
