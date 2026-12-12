# 模块职责与验证

## 从一帧消息到界面

1. `webview/GameWebView.kt` 负责页面配置和导航。每次导航建立新的 `StartupTrace`，收集有限数量的启动信号和资源失败记录。Compose 在 `GameScreen` 移除 WebView 时通过 `GamePage.release` 销毁对应实例。
2. `ws_hook.js` 为每条连接分配编号。遇到异步读取的 Blob 时，同一连接后续消息排队，其他连接独立处理。二进制视图在回调返回前复制。挂起队列和 Android 帧队列均有上限，过载时可能丢帧。
3. `HelperJsBridge` 校验帧头和长度。`SessionWorker` 串行处理帧、重置和模型所有权移交。关闭后拒绝新工作，跳过未开始的帧，保留已接收的模型移交，最后运行一次清理。
4. `SessionEngine` 独占 JNI 句柄和 ONNX 运行器。`native/handles.rs` 用编号查找会话，注销后不再允许新调用。已获得引用的调用可以安全完成。全局锁仅用于管理句柄，每个会话有独立的锁。
5. Rust 的 `session` 为每条连接保留协议解析状态。`bridge/majsoul/actions.rs` 统一转换实时与回放动作，回放仅在结束时提交最终计时状态。`game_state/score` 分离牌编码、听牌预估和役满规则。
6. `session/prism.rs` 缓存模型事件和当前候选。`PrismDecision` 重建牌局，`PrismEncoder` 复用输入缓冲区，`PrismInference` 调用 ONNX。编码及基于该批次的排序须在同一工作线程连续完成。
7. `HelperSessionController` 在主线程发布 HUD 和设置。关闭后排队的 HUD 回调直接退出。`SettlementCoordinator` 独立管理结算页识别、超时与取消。

## 本地检查

在仓库根目录执行。基础检查需要 JDK 21、Node.js 20 或更高版本、Python 3.12、Rust stable 和 protoc。首次运行 Cargo 需要获取依赖。

```sh
bash scripts/check.sh
```

模型转换使用 README 中列出的 Python 依赖。可选环境变量 `PRISM_ASSET_DIR` 指向已下载的资源目录。脚本按原文件名读取，缺少文件时从固定版本下载，两条路径均校验 SHA-256。

```sh
PRISM_REFERENCE_JAR="$PWD/prism-reference.jar" python scripts/prepare_prism_android.py
bash scripts/check_replay.sh /path/to/onnxruntime-1.20.0.jar "$PWD/prism-reference.jar"
```

Android 构建需要 SDK 35、Build Tools 35.0.0、NDK 27.2.12479018、cargo-ndk 和 Gradle 8.10.2。先设置 ANDROID_HOME、ANDROID_NDK_HOME 并准备模型，再执行以下命令。

```sh
rustup target add aarch64-linux-android
(cd rust && cargo ndk -t arm64-v8a -o ../android/app/src/main/jniLibs build --locked --release -p xmahjong_core)
(cd android && gradle :app:assembleDebug)
python scripts/verify_apk.py android/app/build/outputs/apk/debug/app-arm64-v8a-debug.apk
```

在 Linux 上可用 Kotlin 编译产物直接检查 JNI 声明与主机端动态库。此步骤不依赖模拟器。

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p xmahjong_core
java -Djava.library.path=rust/target/debug -cp android/app/build/tmp/kotlin-classes/debug scripts/JniSmoke.java
```

调试签名无法覆盖安装不同签名的正式包。发布时应使用受控的签名凭证，源码归档不包含发布密钥。设备验证请在离线或授权环境中检查首次启动、模型加载时退出、切换后台、渲染进程重建、重置会话与设置持久化。
