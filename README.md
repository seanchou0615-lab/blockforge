# BlockForge

高效能積木式／腳本雙模遊戲引擎核心（Rust），支援 **積木 AST JSON（`.bfproj`）↔ 文字腳本（`.bf`）無損互轉**、**位元組碼編譯器**、**輕量協程虛擬機**，以及 **`winit` + `wgpu` 單次 Draw Call 批次實例化（Instancing）2D / 視覺小說播放器**。

## Workspace 架構

| Crate | 職責 |
|---|---|
| `crates/forge_lang` | 積木語法樹（`ast`）、文字腳本 Parser / Pretty-Printer（雙向無損互轉）、常數折疊與死碼消除、8-byte 緊湊位元組碼編譯器 |
| `crates/forge_vm` | 堆疊式位元組碼 VM、協程排程（`forever`、`wait`、`wait until`）、角色分身（`clone` / `delete_clone`）、事件分派與防凍結迴圈配額 |
| `crates/forge_world` | 與渲染無關的引擎核心：2D 實體座標／速度／碰撞、鍵鼠輸入、相機、視覺小說對話／立繪／分支選項／存讀檔 |
| `crates/forge_cli` | 指令列工具 `forge`：無頭執行、反組譯位元組碼、積木 JSON 與文字腳本互轉、效能基準測試 |
| `crates/forge_player` | 桌面視窗播放器（`winit` + `wgpu`）：單一 Draw Call 批次繪製矩形、抗鋸齒 SDF 圓形、內建像素字型、視覺小說對話框與 F3 效能 HUD |

## 快速開始

### 1. 在你的電腦啟動 2D / 視覺小說桌面視窗

```bash
# 執行 2D 打磚塊範例（方向鍵或 A/D 移動、空白鍵發球、F3 切換效能 HUD）
cargo run --release -p forge_player -- examples/breakout.bf

# 執行視覺小說分支劇情範例（空白鍵/Enter 推進對話、數字鍵 1~2 或滑鼠點擊選項）
cargo run --release -p forge_player -- examples/vn_demo.bf
```

### 2. CLI 工具：互轉積木 JSON、反組譯與效能測試

```bash
# 文字腳本 (.bf) <-> 積木語法樹 JSON (.bfproj) 無損轉換
cargo run -p forge_cli -- to-json examples/breakout.bf > breakout.bfproj
cargo run -p forge_cli -- to-text breakout.bfproj

# 檢視編譯後的位元組碼
cargo run -p forge_cli -- disasm examples/breakout.bf

# 執行 3,000 個並行分身協程 x 300 幀的效能基準測試
cargo run --release -p forge_cli -- bench --clones 3000 --frames 300

# 執行完整測試套件
cargo test
```

## 路線圖

- [x] **階段 1**：積木 AST ↔ 文字腳本雙向轉換、位元組碼編譯器、協程與分身 VM、CLI 工具
- [x] **階段 2**：`winit` + `wgpu` 單次 Draw Call 批次實例化 2D 渲染與視覺小說基礎對話／選項 UI
- [ ] **階段 3**：`egui` 視覺化拖拉積木桌面編輯器（`forge_editor`）與圖片材質圖集（Texture Atlas）
- [ ] **階段 4**：完整視覺小說存讀檔介面、立繪轉場與音效（`rodio` / `kira`）
- [ ] **階段 5**：3D 網格／glTF 模型、相機與光照模組
