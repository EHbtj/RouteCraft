# RouteCraft

RouteCraftは、SolidCraftの3Dビューで配管、アルミフレーム、ダクトの経路と接続関係を直接編集するプラグインの設計プロジェクトです。

**現在は設計レビュー段階です。** このリポジトリには設計資料を収録しています。実行可能なプラグインやインストーラーはまだありません。

## 目指す操作

T字配管を選ぶと、端点、区間の中央、分岐点にハンドルが現れます。分岐点をドラッグすると、機器に固定された端点を保ちながら、接続可能な経路をプレビューします。

```text
移動前                  移動後の候補
     D 固定                  D 固定
     │                       └────┐
A────B────────C         A─────────B───C
```

候補が複数あれば Tab と Shift＋Tab で切り替えます。マウスを離すと表示中の候補を検証し、成功すれば確定します。変更をまとめて確定した場合は、1回のUndoで元に戻せます。

## 設計資料

**[SolidCraft標準版での実現性調査](docs/stock-solidcraft-feasibility.md)** を最初に読んでください。本体を変更せずにT字フレームの分岐を動かした実測結果と、標準スケッチ・外部エディタの設計案をまとめています。

[汎用インタラクティブツールAPI 詳細設計仕様書](docs/solidcraft-interactive-tool-api.md) は本体拡張を想定した目標仕様です。標準版で利用できる機能と区別してください。

| 調べたいこと | 読む箇所 |
| --- | --- |
| SolidCraftとRouteCraftの責務 | [設計の前提](docs/solidcraft-interactive-tool-api.md#scope) |
| プラグインの登録と実行 | [WITとManifest](docs/solidcraft-interactive-tool-api.md#integration) |
| クリックから確定までの動作 | [操作の流れ](docs/solidcraft-interactive-tool-api.md#flow) |
| プレビュー失敗・取消・Undo | [モデル更新](docs/solidcraft-interactive-tool-api.md#model) |
| WITの型、IDの寿命、完了通知 | [本体とプラグインの境界契約](docs/solidcraft-interactive-tool-api.md#contract) |
| 入力と非同期計算の競合 | [状態遷移](docs/solidcraft-interactive-tool-api.md#lifecycle) |
| 仕様を満たすかの判断 | [受入シナリオ](docs/solidcraft-interactive-tool-api.md#tests) |

## 設計の境界

| 担当 | 責務 |
| --- | --- |
| [SolidCraft 本体（tangency-labs/solidcraft）](https://github.com/tangency-labs/solidcraft) への拡張案 | 入力、選択、スナップ、ハンドル、描画、仮モデル、編集ロック、Undo、Wasm実行 |
| RouteCraft | 経路と接続関係の管理、変更範囲の特定、解決候補の生成 |
| 用途別の処理 | 配管の継手、フレームの伸縮、ダクトの断面などの規則 |

現在は本体を変更せずに経路編集を実現する方法を比較しています。標準スケッチを使う範囲と、別画面で独自操作を提供する範囲は検討中です。

## AIや開発者が設計を引き継ぐとき

1. 仕様書の「合意」「提案」「要検証」を区別してください。API名と型の例はレビュー用です。
2. 対象のSolidCraftのコミットを記録し、参照版との差分を確認してください。
3. 設計変更を提案するときは、影響する要件ID、具体例、失敗時の挙動、追加する検証項目を示してください。
4. 仕様を変更したら、詳細仕様書と対応する受入シナリオを同時に更新してください。
