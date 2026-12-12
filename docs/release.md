# 云编译与发布

工作流位于 [android-apk.yml](../.github/workflows/android-apk.yml)。推送到 main、提交 PR 或手动运行会构建未签名的 ARM64 Release 包。普通构建不读取签名材料。只有设置仓库变量 AUTO_PUBLISH 为 true 并推送符合版本号的 v 标签才会在测试和编译成功后进入签名发布任务。

## 签名准备

维护者应在受控设备保存 PKCS12 文件和独立备份。使用同一个强密码保护密钥及密钥库。默认别名为 xmahjong，也可在仓库 Actions Variables 中设置 SIGNING_KEY_ALIAS。切勿把文件、密码或 Base64 内容发到聊天、日志或仓库。

在 Settings → Secrets and variables → Actions 中配置两个 Repository secrets。SIGNING_P12_BASE64 保存密钥库文件的 Base64，SIGNING_STORE_PASSWORD 保存密码。也可在已登录 GitHub CLI 的终端从仓库根目录运行：

```sh
base64 < /private/path/release.p12 | tr -d '\n' | gh secret set SIGNING_P12_BASE64
gh secret set SIGNING_STORE_PASSWORD
```

## 离线签名

未启用自动发布时，可下载成功构建的 arm64-unsigned 制品。核对构建提交、模型文件与编译版本后，在项目根目录将制品中的模型放回 android/app/src/main/assets/，设置 ANDROID_HOME、SIGNING_STORE_FILE 和 SIGNING_STORE_PASSWORD，运行 `bash scripts/sign_release.sh 未签名.apk 正式包.apk`。将签名 APK 与同名 .sha256 文件一起附到对应 Release。签名文件留在本地。

## 发布检查

1. 确认 Android versionName 与 Rust 核心版本一致，versionCode 大于上一版。更新 CHANGELOG.md，注明签名变更和升级限制。
2. 为通过审查的提交推送版本标签，例如 v1.2.0。在 Actions 中查看测试、模型回放、ARM64 编译与签名结果。
3. 下载 Releases 中的 APK 和校验文件，运行 `sha256sum -c 文件名.apk.sha256`，再用 Android Build Tools 的 `apksigner verify --print-certs 文件名.apk` 核对证书。

发布任务以标签为准，不覆盖已有 Release。若签名任务失败，修复配置后仅重跑失败任务。未签名产物不能直接安装。
