# 微湖大 Windows 版插件

本仓库维护通过[微湖大 Windows 客户端](https://github.com/CuminCom/WeiHuda_PC)「插件中心」分发的插件源码。插件中心、Wasm 沙箱、权限控制、安装与验签由客户端主仓库维护。插件和客户端各自管理版本，独立发布。

## 插件中心可用插件

下表根据[正式插件目录](https://github.com/CuminCom/WeiHuda_PC_Plugins/releases/download/plugin-directory/plugin-catalog-v2.json)整理：

| 插件 | 当前版本 | 核心功能 |
| --- | --- | --- |
| 期终教学评价 | [v1.0.3](https://github.com/CuminCom/WeiHuda_PC_Plugins/releases/tag/v1.0.3) | 查询本学期的评价任务、课程和状态；为勾选的课程批量设置评分，按课程逐项调整评分，并填写学校提供的文字意见项。经用户确认后，可按课程暂存，并对支持的评教任务执行最终提交。 |
| 选课助手 | [v0.2.2](https://github.com/CuminCom/WeiHuda_PC_Plugins/releases/tag/enrollment-v0.2.2) | 按完整教学班编号建立选课清单、排序和添加备注；设定开始时间并确认计划后，按计划执行，显示进度和学校回执。需微湖大 **v1.0.9 或更新版本**，执行期间须保持客户端开启和当前账号登录。选课结果以学校回执及本人已选记录为准。 |

在客户端打开「插件中心」，选择插件并查看所需权限，安装、启用后即可从侧栏打开。也可在插件中心点击「检查更新」。实际能否安装以当前客户端的兼容性提示为准。

## 从源码构建

- **期终教学评价**：源码在 [`evaluation/`](evaluation/)，目录元数据模板为 [`catalog-entry.json`](catalog-entry.json)。评教的清单字段内置于[客户端签名工具](https://github.com/CuminCom/WeiHuda_PC/blob/main/src-tauri/src/bin/plugin_sign.rs)，打包时生成签名清单。
- **选课助手**：源码在 [`enrollment-plugin/`](enrollment-plugin/)，使用该目录下的[插件清单](enrollment-plugin/manifest.json)和[目录元数据模板](enrollment-plugin/catalog-entry.json)。

安装 Rust 的 `wasm32-unknown-unknown` 目标后，在上面对应的插件源码目录内运行下列命令，使 Cargo 读取该插件目录内的配置。此命令仅构建 Wasm 模块，不生成可安装的签名插件包。

```powershell
cargo build --locked --release --target wasm32-unknown-unknown
```

各插件的版本以各自的 `Cargo.toml` 为准，并同步到对应的 `Cargo.lock` 和签名清单；客户端的版本不是插件版本。升级插件时，请一并检查客户端的打包、预览及源码归档配置中是否仍引用旧版文件名。

## 打包、签名与分发（维护者）

从客户端仓库根目录运行[插件发布脚本](https://github.com/CuminCom/WeiHuda_PC/blob/main/scripts/build-plugin-release.ps1)。脚本构建并签署 `.whpkg`，生成并验证签名目录，并输出 SHA-256 校验值；产物默认写入客户端仓库的 `release/plugin-release/<发布标签>/`。维护者签名密钥受本机 Windows DPAPI 保护，不得复制、公开或交给插件作者。

更新统一目录时使用 `-UnifiedDirectory`，并提供含 `min_host_version` 的目录条目模板；用 `-PreviousSignedDirectory` 传入上一份已签名目录，以保留其他插件条目。以下命令仅用于构建期终教学评价插件及其**旧版客户端目录**，不会更新统一目录：

```powershell
./scripts/build-plugin-release.ps1 -CatalogEntryTemplate ../WeiHuda_PC_Plugins/catalog-entry.json
```

各插件的 `.whpkg` 随各自的 GitHub Release 分发；签名的 `plugin-catalog-v2.json` 单独放在固定的 [`plugin-directory` Release](https://github.com/CuminCom/WeiHuda_PC_Plugins/releases/tag/plugin-directory)。评教 Release 另附签名的 `plugin-catalog.json`，供使用旧目录的客户端读取。

发布前应审查源码及产物，核对目录签名、插件包摘要和客户端安装流程。客户端在安装前验证目录签名、包的 SHA-256 摘要和包内签名清单。`catalog-unsigned.json` 仅供本地审查；不得提交或上传未签名目录、密钥及其受保护副本、凭据、学生数据、请求捕获或诊断日志。

创建 GitHub Release 或上传发布附件前，须取得本次发布的明确授权。详细要求见客户端的[插件安全、权限与分发规则](https://github.com/CuminCom/WeiHuda_PC/blob/main/docs/PLUGINS.md)。
