# X 麻将助手

Android 四人立直麻将研究工具。应用通过 WebView 加载雀魂国服页面，在手机上计算向听、听牌点数和候选动作。推理使用随应用打包的 Epsilon-Prism v760，无需配置模型服务器或 API 密钥。

[下载最新版本](https://github.com/Mr-Shen666/x-mahjong-helper/releases/latest) · [更新记录](CHANGELOG.md) · [构建状态](https://github.com/Mr-Shen666/x-mahjong-helper/actions/workflows/android-apk.yml) · [架构与测试](docs/architecture.md) · [反馈问题](https://github.com/Mr-Shen666/x-mahjong-helper/issues)

> 本项目与游戏运营方无隶属关系。请仅在离线牌谱研究、模拟测试或运营方明确授权的环境中使用。请勿在真人线上对局或比赛中使用实时建议、自动操作或自动匹配，也请勿用于赌博或欺诈。

## 安装与更新

| 项目 | 要求 |
| --- | --- |
| 操作系统 | Android 8.0（API 26）或更高 |
| 处理器 | 64 位 ARM，ABI 为 arm64-v8a |
| 网页环境 | 支持 WebGL 2 的 Android System WebView |
| 游戏范围 | 雀魂国服四人立直麻将，不提供三人麻将推荐 |
| 网络 | 页面加载、账号登录和游戏服务需要联网，模型推理在本机完成 |

1. 打开 [Releases](https://github.com/Mr-Shen666/x-mahjong-helper/releases)，在对应版本的 Assets 中下载以 `-arm64-v8a.apk` 结尾的文件。Source code 压缩包供开发者使用。
2. 将 APK 的 SHA-256 与同名的 `.sha256` 文件比对。Linux 可在下载目录运行 `sha256sum -c 文件名.apk.sha256`。
3. 确认来源后安装。升级前先阅读该版本的签名说明。v1.2.0 沿用 v1.1.16 的正式签名。旧版签名材料曾公开，请务必从本仓库下载和核对校验文件。不同签名的 APK 无法直接覆盖安装，卸载会清除本地设置和登录状态。

## 界面与设置

- **候选动作**最多显示三项。百分比是模型分数转换后的相对权重，不代表和牌概率或胜率。立直候选包含具体弃牌。
- **向听与听牌**显示当前向听数、等待牌、剩余可见推算枚数及荣和、自摸点数。点数随场况变化，实际结算以游戏为准。
- **悬浮窗**可在设置中调节透明度。自动下牌和自动续局首次安装时均关闭。
- **重置状态**清空当前解析和推理状态，保留设置。**重启**还会重新加载游戏页面。

## 常见问题

| 现象 | 检查方法 |
| --- | --- |
| 页面黑屏或长时间加载 | 更新 Android System WebView，确认网络及 WebGL 2 可用，再重试。错误页可复制启动诊断。 |
| 能进入页面但没有候选 | 确认是四人场、座位已识别且有可选动作。模型加载失败时应用会停用推荐。 |
| 安装提示冲突 | 核对设备 ABI、已装版本和签名。调试包和正式包使用不同签名。 |
| 重连后显示异常 | 先重置状态，再重启页面。反馈时附上脱敏后的重现步骤。 |

## 数据与隐私

WebView 访问游戏服务，应用在本机解析游戏消息并执行 CPU 推理。设置保存在本地。登录信息由游戏页面处理。请勿在公开问题、截图或诊断中附带账号凭据、Cookie、原始网络帧、令牌或签名文件。详见[安全说明](SECURITY.md)。

## 构建与贡献

使用 JDK 21、Python 3.12、Node.js 20 以上、Rust stable 和 protoc。Android 构建另需 SDK 35、Build Tools 35.0.0、NDK r27c 与 Gradle 8.10.2。在仓库根目录执行以下命令。

```sh
bash scripts/check.sh
python -m pip install 'numpy==1.26.4' 'onnx==1.17.0'
python -m pip install --index-url https://download.pytorch.org/whl/cpu 'torch==2.7.1'
python scripts/prepare_prism_android.py
```

继续阅读[本地编译和回放验证](docs/architecture.md)、[云编译与发布](docs/release.md)及[贡献指南](CONTRIBUTING.md)。签名私钥、模型和本地构建产物不提交到仓库。

## 来源与许可

本项目保留 Akagi 及相关上游项目的署名。原有代码适用 [Apache License 2.0](LICENSE.txt)。各第三方组件遵循各自许可，详见 [NOTICE](NOTICE)。

- [Epsilon-Prism v760](https://github.com/KoutaChan/Epsilon/releases/tag/epsilon-prism-v760) 的原版权重和转换后的 ONNX 权重采用 MIT 许可。
- [Epsilon 编码器与规则引擎对应源码](https://github.com/KoutaChan/Epsilon/tree/6a3698f779072b7ee945fc19b1e21531db5517df)采用 GPL-3.0。兼容性修改见 [Android 资源准备脚本](scripts/prepare_prism_android.py)。
- [mortal_obs](rust/mortal_obs/Cargo.toml) 的许可声明为 AGPL-3.0-or-later。
