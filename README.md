# X麻将助手

[![Build Android APK](../../actions/workflows/android-apk.yml/badge.svg)](../../actions/workflows/android-apk.yml)
[![Latest Release](https://img.shields.io/github/v/release/Mr-Shen666/x-mahjong-helper)](../../releases/latest)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE.txt)

专为安卓手机打造的 **雀魂国服 · 四人麻将** 离线 AI 实时辅助工具。内置 **Mortal v4 (`shinkuan/Mortal_v4` · `model_v4_20240308_best_min`)** 本地推理引擎与 Rust 协议解析核心，免 Root、免 CA 证书、免代理/VPN，安装即用。

> **免责声明**：本项目仅供学习、复盘与技术研究交流使用。请理性使用并遵守相关平台规则，任何账号相关风险由使用者自行承担。

---

## 主要功能

- **开箱即用，零环境配置**
  - 内置全屏横屏雀魂国服 WebView 环境，自动注入协议拦截脚本，无需 Root、无需安装 CA 证书、无需配置代理或 VPN。
  - 固定 Release 签名密钥，后续版本可直接覆盖安装，保留雀魂登录状态。
- **离线 AI 实时推荐（MAKA 风格提示）**
  - 搭载 [`shinkuan/Mortal_v4`](https://github.com/shinkuan/Mortal_v4) 最新版 **Mortal v4** 模型（[`shinkuan/Mortal_20240308`](https://huggingface.co/shinkuan/Mortal_20240308) `model_v4_20240308_best_min.pth`，54 层 256 通道，线性层 INT8 量化 ONNX），通过 ONNX Runtime 在手机端全程本地离线推理。
  - 出牌（打）、吃、碰、杠（含二阶段杠牌推理）、立直、跳过、自摸 / 荣等操作提示统一对齐 **雀魂国服 MAKA 牌谱分析** 样式与高亮风格。
  - 支持无损保序帧转发、断线重连恢复与读秒预算控制，复杂局势下依然稳定同步。
- **可拖拽精简悬浮窗（HUD）**
  - **收起状态**：展示 MAKA 风格 Top-3 操作推荐；本人听牌时，按雀魂国服四人麻将规则实时列出每张待牌的 **荣和点数** 与 **自摸点数**（支持赤五待牌区分、高安目高亮与无役 / 振听提示）。
  - **展开状态**：精简展示当前向听数 / 听牌状态、振听状态与宝牌指示牌。
  - 支持自由拖拽悬浮窗位置，并可在设置中调节透明度。
- **智能托管（四人段位场）**
  - 点击悬浮窗右上角设置图标进入 **「X麻将助手 设置」**，可按需开启 **自动下牌**，并自定义最快 / 最慢下牌时间区间。
  - 支持开启 **对局结束自动下一把**，自由选择续打的四人段位场（铜 / 银 / 金 / 玉 / 王座 · 四人东或四人南）。
  - 设置页内置 **「重启」** 与 **「重置状态」** 按钮，遇到异常或状态不同步时可一键恢复。

---

## 下载与安装

1. 前往本仓库的 [**Releases**](../../releases/latest) 页面，下载最新版的 `.apk` 安装包（支持 `arm64-v8a` / `armeabi-v7a`）。
2. 在安卓手机上直接安装（如系统提示「允许安装来自此来源的应用」，点击允许即可）。
3. 打开 **X麻将助手**，登录雀魂国服账号即可开始四人麻将对局。

> **建议环境**：Android 8.0（API 26）及以上系统，并建议在应用商店将系统组件 **Android System WebView** 更新至较新版本，以获得最佳画面流畅度与兼容性。

---

## 技术架构

```text
雀魂国服 WebView (ws_hook.js / game_canvas_layout.js)
        │  WebSocket 协议帧 (无损保序转发)
        ▼
Kotlin JNI Bridge (MahjongCore.kt)
        │
        ▼
Rust 核心库 (xmahjong_core)
  ├── liqi.proto 协议解析 (prost / prost-reflect)
  ├── 对局状态追踪与听牌/点数计算 (riichienv-core)
  └── 1012×34 观测特征编码 (mortal_obs)
        │
        ▼
ONNX Runtime Android (MortalOnnxRunner.kt / mortal_v4.onnx)
        │
        ├──▶ Jetpack Compose 悬浮窗 (HelperHudOverlay.kt)
        └──▶ 智能托管控制器 (MajsoulAutoPlayer.kt)
```

### 目录结构

```text
.
├── .github/workflows/
│   └── android-apk.yml          # GitHub Actions 自动构建与 Release 发布工作流
├── android/                     # Android 客户端 (Kotlin + Jetpack Compose)
│   └── app/src/main/
│       ├── assets/              # ws_hook.js、画布布局脚本、牌面图片与 ONNX 模型存放目录
│       └── java/com/xmahjong/helper/
│           ├── ai/              # MortalOnnxRunner (ONNX Runtime 推理封装)
│           ├── autoplay/        # MajsoulAutoPlayer (自动下牌与自动续打)
│           ├── jni/             # MahjongCore (Rust JNI 接口声明)
│           ├── model/           # HUD 与配置数据模型
│           ├── ui/              # Compose 悬浮窗、牌面组件与设置弹窗
│           ├── webview/         # 雀魂国服 WebView 容器与 JS 桥接
│           └── MainActivity.kt  # 主界面与会话生命周期调度
├── rust/                        # Rust 核心工作区
│   ├── xmahjong_core/           # Android JNI 动态库 (协议解析、状态分析、自动打牌策略)
│   ├── mortal_obs/              # Mortal 观测特征编码与状态表示
│   └── native_bot/              # Bot 适配、动作编解码与回放测试
├── scripts/
│   └── export_mortal_onnx.py    # 将 Mortal v4 PyTorch 权重导出为 INT8 ONNX 模型
├── LICENSE.txt                  # Apache-2.0 开源许可证
└── NOTICE                       # 第三方开源组件与参考项目声明
```

---

## 从源码构建

完整的自动化构建流程可参考 [`.github/workflows/android-apk.yml`](.github/workflows/android-apk.yml)。如需本地构建，请准备以下环境：

- **JDK 17** & **Android SDK**（`compileSdk 35`、`build-tools 35.0.0`、`NDK 27.2.12479018`）
- **Rust 工具链**（安装目标：`aarch64-linux-android`、`armv7-linux-androideabi`）与 [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk)
- **Protobuf 编译器**（`protoc`，用于编译 `liqi.proto`）
- **Python 3.12**（用于导出 ONNX 模型，需 `torch`、`onnx`、`onnxscript`、`onnxruntime`）
- **Gradle 8.10+**

### 构建步骤

1. **导出 Mortal v4 INT8 ONNX 模型**：

   ```bash
   python scripts/export_mortal_onnx.py \
     --pth /tmp/model_v4_20240308_best_min.pth \
     --out android/app/src/main/assets/mortal_v4.onnx
   ```

2. **编译 Rust JNI 动态库**（`arm64-v8a` & `armeabi-v7a`）：

   ```bash
   cd rust
   cargo ndk \
     -t arm64-v8a \
     -t armeabi-v7a \
     -o ../android/app/src/main/jniLibs \
     build --release -p xmahjong_core
   ```

3. **打包 Android Release APK**：

   ```bash
   cd ../android
   gradle assembleRelease --no-daemon
   ```

   构建产物位于 `android/app/build/outputs/apk/release/`。

---

## 常见问题

- **进入游戏后黑屏或长时间加载**：请检查当前网络环境，点击悬浮窗右上角设置中的 **「重启」** 或页面错误提示中的「重新加载」重试；如仍异常，请在手机应用商店更新系统组件 **Android System WebView**。
- **中途切后台或断线重连后状态不同步**：进入设置点击 **「重置状态」** 或 **「重启」** 即可恢复同步。

---

## 致谢与许可证

本项目基于 **Apache-2.0** 许可证开源，完整的第三方开源组件声明与协议参考详见 [LICENSE.txt](LICENSE.txt) 与 [NOTICE](NOTICE)。

感谢以下开源项目与模型工作对本项目的启发或支持：

- [Mortal](https://github.com/Equim-chan/Mortal) / [`shinkuan/Mortal_v4`](https://github.com/shinkuan/Mortal_v4) / [`shinkuan/Mortal_20240308`](https://huggingface.co/shinkuan/Mortal_20240308)（Mortal v4 AI 模型权重）
- [Akagi v3](https://github.com/Shinkuan/Akagi) / [Washizu](https://github.com/nanomena/Washizu)（协议桥接与自动化架构参考）
- [RiichiEnv (`riichienv-core`)](https://github.com/smly/RiichiEnv)（立直麻将核心状态与点数计算）
- [mahjong-helper](https://github.com/EndlessCheng/mahjong-helper)（麻将分析算法参考）
- [MajsoulMax-rs](https://github.com/Xerxes-2/MajsoulMax-rs)（雀魂 WebSocket 线协议格式参考）
