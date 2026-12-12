# 批量压缩转换工具

Windows 桌面应用。拖入文件或文件夹，选择压缩程度、目标格式和保存位置，即可离线批量导出。每批最多 500 个文件，文件夹的子目录结构会保留。

设置中可切换浅色、深色或跟随系统。工具会记住压缩程度、格式和保存目录。导出完成后可查看体积变化并打开输出目录。单张图片重新编码后，拖动分隔线即可对比原图和导出图。

按 Ctrl + O 添加文件，Ctrl + Shift + O 添加文件夹，Ctrl + V 粘贴从资源管理器复制的文件或文件夹。选中文件后按 Delete 仅从列表移除。

![应用界面](docs/screenshot.png)

图片支持 JPG、PNG、WebP、BMP、ICO，视频支持 MP4、MOV、MKV、WebM、AVI。指定输出格式时，每种媒体统一使用各自的目标格式。原文件始终保留。已经很小的图片，或同格式压缩收益不足的文件，直接复制到输出目录。PNG 保持像素质量，采用无损编码。BMP 和 ICO 同格式时直接复制。

已有本地便携构建时，打开 `portable/批量压缩转换工具.exe` 即可。请将同目录的 `ffmpeg.exe` 与应用一起保留。需要 Windows x64 和 WebView2 运行时。

## 开发和构建

需要 Node.js、Rust MSVC 工具链、Windows WebView2，以及带 libx264、libvpx、libwebp、libopus、libmp3lame 的 FFmpeg。FFmpeg 可放在可执行文件旁边，也可配置到 PATH。

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build -- --no-bundle
```

构建后的程序在 `src-tauri/target/release/batch-media-tool.exe`。第一次配置开发环境需要下载依赖。程序运行时媒体处理完全在本机完成。

## 开发自测

构建后在仓库根目录运行 `.\Tests\desktop-smoke.ps1`。脚本生成临时媒体，启动桌面程序，并验证三语切换、混合导入、导出与文件保护。
