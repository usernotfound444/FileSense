# FileSense

Know your files. Reclaim your space.

FileSense is an offline Windows desktop workspace for exploring storage, finding duplicate files, organizing folders and reviewing cleanup candidates. Developed by B D Chandan Behera.

## Getting started

Install Node.js, stable Rust and the Windows desktop build prerequisites for Tauri 2. Microsoft Visual C++ Build Tools with the Windows SDK are the standard Windows toolchain. Microsoft Edge WebView2 Runtime is required to run the application.

```powershell
npm ci
npm run tauri dev
```

For a release installer run `npm run tauri build`. See [DEVELOPMENT.md](DEVELOPMENT.md) for the local GNU toolchain used in this workspace and [BUILD_STATUS.md](BUILD_STATUS.md) for verification and packaging status.

The first launch starts with an empty index. Select a drive or folder and scan it to populate the workspace. All file operations require review except explicitly activated automation rules. See [USER_GUIDE.md](USER_GUIDE.md).

## Project documents

- [Architecture](ARCHITECTURE.md)
- [Security](SECURITY.md)
- [Development](DEVELOPMENT.md)
- [Build status](BUILD_STATUS.md)
- [Changelog](CHANGELOG.md)

