# tt-bare

[English](README.md) | 日本語

**Tenstorrent Blackhole P150a の演算カーネルを Rust で記述し、実機で動かすためのライブラリです。**

`tt-bare` を使うと、P150a に搭載された RISC-V コアで自分で書いた Rust コードを直接実行できます。個別のカーネルやタイル間のデータ転送を細かく制御できるほか、高水準のテンソル API を使って行列積・縮約・正規化などの計算を行うこともできます。

ホスト側のプログラムとデバイス側のカーネルは、`cargo build` でまとめてビルドします。ビルド時に手続きマクロが `rustc` と Rust 付属の `rust-lld` を呼び出し、`no_std` の RISC-V 機械語を生成します。生成した命令列とメモリ配置を検査したうえで、実行イメージを Linux 向けホストバイナリに埋め込みます。TT-Metalium、Python、SFPI、C/C++ コンパイラは必要ありません（ホスト側のビルドやテストには `tools/rust-lld` 経由で Bash と標準の Linux システムライブラリを使用します）。ホストライブラリは `#![no_std]` で外部の実行時依存は `rustix` のみ、CLI は静的リンクされた単一の ELF バイナリとして生成されます。

現在は x86-64 Linux マシンに搭載した 1 枚の Blackhole P150a を対象としています。

> [!WARNING]
> 実行時には `/dev/tenstorrent/0` を専有する必要があります。`tt-bare` はタイルのリセットを制御し、L1 SRAM や GDDR6 に直接書き込みます。同じカードを使用している TT-NN や TT-Metalium などのプロセスを終了してから実行してください。`Device::open()` はファイルロック、NoC の座標変換、各ワーカーのリセット状態を確認したうえで、全 120 Tensix タイル・NIU カウンタ／レーン・DRAM ポート設定・L1 SRAM・アプリケーション用 GDDR6 を自動でクリーン初期化するため（約 140 ms、`Device::clean()` で明示呼び出しも可）、TT-NN や TT-Metalium 終了後に手動のカードリセットなしで切り替えることができます。ただし、ロックに従わないプログラムとの同時実行による競合は防げません。

## 最初のカーネル

P150a の各 Tensix タイルには、RISC-V のハードウェアスレッド（hart）が 5 つ（BRISC、NCRISC、TRISC0、TRISC1、TRISC2）あります。次の例では、全 120 タイルのすべてのハートで同じ関数を実行します。

```rust
use tt_bare::{Device, TILES};

#[tt_bare::kernel]
fn rotate(tile: u32, hart: u32, value: u32) -> u32 {
    (value ^ tile).rotate_left(hart)
}

fn main() -> tt_bare::Result<()> {
    let mut device = Device::open()?;
    let output = rotate(&mut device, &[7; TILES])?;
    assert_eq!(output[0], [7, 14, 28, 56, 112]);
    Ok(())
}
```

`rotate` の本体は P150a 上で動作し、`main` 内の呼び出しはホスト側で実行されます。`#[tt_bare::kernel]` を付けると、カーネルを起動して結果を回収するホスト側関数（`rotate`、タイルを指定して起動する `rotate_on`、実行イメージを返す `rotate_image`）が生成されます。入力はタイルごとに 1 個、戻り値はハートごとに 1 個のため、1 回の起動で 600 個の結果が得られます。

同じデバイスハンドルを使って複数のカーネルを順に実行するサンプルは [examples/harts.rs](examples/harts.rs) にあります。

## 動作の仕組み

P150a には 120 個の Tensix タイルが並び、2 系統の 2D トーラス型チップ内ネットワーク（NoC 0 と NoC 1）で結ばれています。各タイルは 5 個の RISC-V ハート、タイル内 SRAM（L1）、Matrix Engine、SFPU、TRISC2 用 RVV ベクトル演算器を備えています。タイル間の通信と 8 バンクの GDDR6 へのアクセスは NoC を介して行います。

```text
ビルド時                                   実行時
────────                                   ──────
#[tt_bare::kernel] / #[tt_bare::tile]      ホストアプリ（Device / Session）
        │                                          │
        ▼                                          ▼
rustc + rust-lld (riscv32im)               Tenstorrent Linux KMD（PCIe TLB / DMA）
        │                                          │
        ▼                                          ▼
ELF・命令・スタックの検査                  Blackhole P150a
        │                                    ├── 120 Tensix タイル（5 ハート + L1 + Matrix/SFPU/RVV）
        ▼                                    ├── NoC 0 / NoC 1 ──► 8 バンク GDDR6
ホスト ELF に埋め込み                        └── 4 クラスタ SiFive X280（オプション）
```

### 抽象度の選び方

用途に応じて高水準の API を使うことも、個々の演算器やデータ転送を直接制御することもできます。`Session` が確保した GDDR6 上のテンソル領域を、自分で書いたカーネルから直接読み書きすることも可能です。

| 層 | 主なインターフェース | 制御できる範囲 |
| --- | --- | --- |
| テンソル | `Session`, `Tensor`, `TypedTensor` | 演算、ビュー、および明示的なホスト転送（中間結果は GDDR6 に保持） |
| 実行計画 | `Schedule`, `prepare_matmul`, `bind_right` | データ配置の変換、作業領域の上限、参加タイルの選択、重みと符号化結果の再利用 |
| 共通カーネル | `#[tt_bare::kernel]`, `PreparedKernel`, `run_batch` | 選択したタイルの全 5 ハートで単一の Rust 関数を実行 |
| 役割別カーネル | `#[tt_bare::tile]` | `brisc`、`ncrisc`、`trisc0`、`trisc1`（`sfpu!`）、`trisc2`（`rvv!`）ごとに別処理を指定 |
| 低レベル機能 | `tt::transfers`, `tt::Semaphore`, `tt::Mesh`, `matrix::Tile` | 明示的な L1/GDDR6 間のデータ転送、同期、マルチキャスト、集合通信、Matrix パイプライン |

P150a には、このほかに 16 コアの SiFive X280（4 クラスタ × 4 コア）が載っています。通常の Tensix 利用では X280 を起動する必要はありません。`--features x280` を有効にすると、RV64GCV ジョブ実行、デバイス内コマンドグラフ、Tensix と X280 を併用したテンソル演算が利用できます。クラスタを起動する前に、必ず [x280/README.md](x280/README.md) を確認してください。

## ビルドと実行

x86-64 Linux、Rust 1.100.1、Tenstorrent KMD 2.13.0、P150a ファームウェア 19.17.2.0 で動作を確認しています。

```sh
rustup target add riscv32im-unknown-none-elf
cargo build --release --locked
cargo test --release
```

ビルドとホスト側の単体テストには実機は不要です。`/dev/tenstorrent/0` の P150a を専有できる環境では、次を実行して動作を確認できます。

```sh
./target/release/tt-bare demo
```

正常に完了すると次のように表示されます。

```text
Rust: 120 tiles x 5 harts passed
```

カーネルから生成されたアセンブリコード、リンカマップ、検査レポートを確認したい場合は、ビルド時に環境変数 `TT_BARE_EMIT_DIR` を指定します。オフライン検証スクリプト（`tools/check-build`、`tools/check-roles`、`tools/check-compiler`）や実機テストの実行手順は [CONTRIBUTING.md](CONTRIBUTING.md) にまとめています。

## テンソルを使う

`Session` はデバイスハンドルを所有し、8 バンクの GDDR6 上にテンソル領域を確保します。複数の演算を続けて実行しても中間結果は GDDR6 に留まり、入力の送信や結果の読み戻しは明示的に行います（制御メッセージやカーネルコードの転送は引き続き PCIe 経由で行います）。

```rust
use tt_bare::Device;

fn main() -> tt_bare::Result<()> {
    let session = Device::open()?.into_session();

    let a = session.from_slice([1, 2], &[1., 2.])?;
    let b = session.from_slice([2, 1], &[3., 4.])?;

    let c = a.matmul(&b)?;
    assert_eq!(c.to_vec()?, [11.]);
    Ok(())
}
```

テンソル API では、ゼロコピーのビュー操作（`slice`、`transpose`、`reshape`、`broadcast_to`。実体化は `contiguous()` で明示します）、`Prepared::bind_left` / `bind_right` による重みと符号化結果の再利用、バッチ行列積、13 種類の `TypedTensor` 格納形式（`Bf16`、`F16`、`F8E4M3Fn`、`Bfp8`、`Bfp4` など）を扱えます。このほか、厳密な縮約演算、要素演算、活性化関数、正規化、Gather/Scatter に加え、`Tuner` による自動チューニングとルーフライン計測（[examples/autotune.rs](examples/autotune.rs)）も利用できます。

具体的なコードは [examples/automatic.rs](examples/automatic.rs)、[examples/views.rs](examples/views.rs)、[examples/reuse.rs](examples/reuse.rs)、[examples/reduce.rs](examples/reduce.rs)、[examples/moe_block.rs](examples/moe_block.rs) を参照してください。

### FP64 行列積のモード

`matmul` は Ozaki スキームを用い、低精度演算器を組み合わせて全 120 タイルで FP64 行列積を計算します。精度と速度の要件に応じて 4 つのモードから選べます。

- `Mode::Fast` と `Mode::Accu` は、内積の補正パスを省いて高速に計算します。
- `Mode::Guarded`（既定）は、桁落ちや精度劣化の恐れがある内積を検出して再計算します。ただし、すべての入力で正しく丸めた結果を保証するものではありません。
- `Mode::Exact` は、内積を整数で厳密に蓄積し、最後に一度だけ最近接偶数丸めを行います（小規模な出力や作業領域が限られる場合は、Ozaki 経路ではなく直接の厳密内積経路を選びます）。

CLI からも、ヘッダーのない行優先・リトルエンディアン形式の binary64 ファイルに対して同じ計算を実行できます。

```sh
./target/release/tt-bare matmul guarded 1280 1024 1536 A.f64 B.f64 C.f64
```

## 性能

1 枚の Blackhole P150a（KMD 2.13.0、FW 19.17.2.0、Rust 1.100.1）での代表的な実測値です。計測手順、再現コマンド、PCIe DMA・NVMe ストリーミング・X280 グラフ・MoE などの追加結果は [benches/README.md](benches/README.md) にまとめています。

| ワークロード | 実測値 | 条件 |
| --- | --- | --- |
| 120 タイルへのカーネル起動 | 反復 **10.66 µs**、切替 **12.37 µs** | ホスト側実時間の中央値。初回起動は **210.43 µs**（`Device::open` を除く） |
| GDDR6 連続転送（2 GiB） | 読み込み **510.51 GB/s**、書き込み **510.59 GB/s** | 8 バンク使用。VRAM 内コピーは **253.18 GB/s**（NoC 0/1 方向分離） |
| L1 間の直接転送 | 合計 **18.56 TB/s**（リング読み込み） | 全 120 タイル・両 NoC 使用。隣接 1 組は書き込み **85.95 GB/s**、読み込み **85.62 GB/s** |
| FP64 相当の行列積（`Guarded`） | 事前配置済み **21.65 TFLOP/s**、配置変換込み **20.99 TFLOP/s** | M = N = 23,040、K = 19,456、3 回の中央値（`2MNK / 経過時間`）。明示的に選択した純 Rust 実装（`matmul_rust_ozaki`）。既定のアセンブリ実装は **21.51 / 20.91 TFLOP/s** |

極端な指数差や桁落ちを含む 54 条件の精度試験（13,824 要素）では、`Guarded` は正しく丸めた CPU 参照値と 1,593 要素で差が生じました（最大 263 ULP、`disjoint_peaks_25`、K = 32,768）。同じ 54 条件で `Exact` は全要素がビット一致しています。正しい丸めが必要な場合は `Mode::Exact` を使ってください。

## 対応範囲と制限事項

- **対象環境:** x86-64 Linux 上の単一 Blackhole P150a でのみ検証しています。
- **API の安定性:** 現在のバージョンは `0.1.0` です。公開 API は今後のリリースで変更される可能性があります。
- **デバイス上の実行環境は隔離されません:** 生成した RISC-V コードはカード上で直接動作し、L1・NoC・GDDR6 全体にアクセスできます。信頼できるコードだけを実行してください。リンク後の検査器は命令制約・メモリ境界・直接呼び出しのスタック量を検査しますが、間接分岐や静的追跡できないスタック操作を含む関数は `unverified` として扱います。
- **実機で確認された通信停止の条件:** 同一の NoC で高並列の読み込みと書き込みを混在させると、実機で通信が停止する事象を確認しています。`tt-bare` では既定で読み書きの NoC を分離し、同一 NoC 利用時は並列数を制限しています。詳細は [HARDWARE.md](HARDWARE.md) を参照してください。
- **X280 のリセット制約:** X280 クラスタのリセット解除は、カード全体をリセットしない限り元に戻せません。起動と復旧の手順は [x280/README.md](x280/README.md) に記載しています。

## ドキュメント

技術ドキュメントの本文は英語で管理しています。

| ドキュメント | 内容 |
| --- | --- |
| [HARDWARE.md](HARDWARE.md) | 実機と KMD の仕様・制約、書き込み順序、リセット挙動、NoC 停止条件、`ttsim` との差分 |
| [x280/README.md](x280/README.md) | SiFive X280 の初期化、モニタ ABI、ハイブリッドテンソル実行、DMA/RVV コピー、復旧手順 |
| [device/README.md](device/README.md) | デバイスカーネルの構成、`build.rs` のビルド手順、L1 メモリマップ、SFPI 由来コードの来歴、SHA-256 検証 |
| [benches/README.md](benches/README.md) | テスト環境、計測方針、サブシステム別の実測値と再現コマンド |
| [ROADMAP.md](ROADMAP.md) | 現在の開発状況、優先課題、対象範囲 |
| [CONTRIBUTING.md](CONTRIBUTING.md) | オフライン検査スクリプト、再現性確認、実機テスト手順、計測ログの記録形式 |
| [examples/](examples/) | カーネル、SFPU、RVV、Matrix Engine、集合通信、DMA、MoE、プロファイリング、X280 の実行例 |

## ライセンス

[Apache License 2.0](LICENSE) の下で公開しています。
