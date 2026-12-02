# Akagi Android

基于 [shinkuan/Akagi](https://github.com/shinkuan/Akagi) (V3 Rust 核心) 构建的 **安卓原生版日麻实时 AI 辅助工具**。

> 免责声明：本项目仅供学习、复盘与研究使用。游戏官方可能会检测异常行为，任何账号风险由使用者自行承担。

## 核心特性

- **免 Root / 免证书 / 开箱即用**：内置全屏横屏 WebView 浏览器，自动注入 `ws_hook.js` 拦截 WebSocket 帧数据，无需安装 CA 证书、无需配置 VPN。
- **复用 Akagi V3 原版 Rust 核心**：
  - 完整复用上游 **雀魂 (Majsoul Protobuf `liqi.proto`)** 协议桥接。
  - 完整复用上游 `riichienv-core` 牌局状态追踪器与牌效/放铳风险分析引擎。
  - **4 麻默认使用 Mortal v4 `style_reach_high` 模型**（来自 [`jjeyxb/mia-mortal-style`](https://huggingface.co/jjeyxb/mia-mortal-style)，爱立直风格微调权重）：
    - Rust 端内置提取自 `Equim-chan/Mortal` (`libriichi`) 的纯 Rust Mortal v4 特征编码器（`mortal_obs`，精确输出 `1012×34` 特征与 46 维合法动作掩码）。
    - Android 端集成 `ONNX Runtime Android` 本地高速离线推理（ARM NEON 加速），GitHub Actions 会自动从 HuggingFace 下载 `style_reach_high.pth` 并量化转换为 `style_reach_high.onnx` 打包进 APK。
  - **3 麻自动回退 Akagi 内置 `native_bot` 3p 模型**，同样纯离线运行。
- **可拖拽 / 可折叠实时 HUD**：
  - AI Top-3 推荐动作（切牌 / 立直 / 碰 / 吃 / 杠 / 和牌 / 拔北）与置信度进度条。
  - 实时显示向听数、听牌/振听提示、和牌率、待牌与剩余枚数、攻守切牌参考、宝牌指示牌、各家立直与听牌率。
  - 支持在 **雀魂国服 / 雀魂日服 / 雀魂国际服** 之间一键切换，并可调节 HUD 透明度。

## 雀魂网页加载异常

如果游戏画面没有出现，可先从设置或错误提示选择 **仅加载网页**，在不注入牌局分析脚本的情况下重新打开雀魂。也可以选择 **在 Chrome 打开** 直接访问游戏网页。纯网页模式和外部浏览器不提供实时 HUD 分析。设置中的 **恢复牌局分析** 会重新开启应用内分析。

## 目录结构

```text
akagi-android/
├── .github/workflows/android-apk.yml   # GitHub Actions 自动编译 Rust .so 并打包 APK
├── rust/
│   ├── native_bot/                     # Akagi 内置纯 Rust AI 推理引擎与 4麻/3麻模型权重
│   └── akagi_android_core/             # Android JNI 核心库 (libakagi_core.so)
└── android/                            # 原生 Android 工程 (Kotlin + Jetpack Compose)
    └── app/src/main/
        ├── assets/ws_hook.js           # WebView WebSocket 拦截脚本
        └── java/com/akagi/android/     # MainActivity, JNI, WebView, Compose HUD
```

## 如何云端一键打包 APK（推荐，无需本地安装环境）

1. 在 GitHub 上新建一个仓库（Public 或 Private 均可）。
2. 将整个 `akagi-android/` 目录上传/推送到该仓库的 `main` 分支。
3. 打开仓库顶部的 **Actions** 页面，等待 **Build Akagi Android APK** 工作流自动运行完成（首次编译 Rust 依赖约 6–10 分钟，后续因有缓存会更快）。
4. 运行完成后，从 **Artifacts** 下载 APK。未配置发布签名时，`akagi-android-debug-apk` 供测试安装。配置后，`main` 或 `master` 的受信任运行会生成 `akagi-android-release-apk`。

要让后续 APK 可以覆盖安装，请在 GitHub Actions Secrets 中设置 `AKAGI_KEYSTORE_B64`（发布密钥库文件的 Base64 编码）、`AKAGI_KEYSTORE_PASSWORD`、`AKAGI_KEY_ALIAS` 和 `AKAGI_KEY_PASSWORD`，并让各版本使用同一签名证书。已安装且签名不同的调试版无法通过发布 APK 原地升级。

## 本地编译方式（可选）

如果希望在本机编译，需要安装：
- Rust (`rustup target add aarch64-linux-android armv7-linux-androideabi`) + `cargo install cargo-ndk`
- `protoc` (Protobuf 编译器)
- JDK 17 + Android SDK (API 35) + Android NDK 27

执行：
```bash
cd rust
cargo ndk -t arm64-v8a -t armeabi-v7a -o ../android/app/src/main/jniLibs build --release -p akagi_android_core

cd ../android
gradle assembleDebug
```

调试 APK 输出路径为 `android/app/build/outputs/apk/debug/app-debug.apk`。本地构建签名发布版时，以 `AKAGI_KEYSTORE_PATH` 提供密钥库路径，设置与 CI 相同的密码和别名环境变量，再运行 `gradle assembleRelease`。

## 许可证

遵循上游 [Akagi](https://github.com/shinkuan/Akagi) 的 Apache-2.0 许可证。
