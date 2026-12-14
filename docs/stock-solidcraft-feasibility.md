# SolidCraft標準版でのRouteCraft実現性調査

2026-12-14 ｜ Windows版 solidcraft-cli 0.64.0 ｜ [本家の参照版 860ba9e](https://github.com/tangency-labs/solidcraft/tree/860ba9eb006c48153305a80a8a9628790a81f41e)

## 結論

本家のPR、専用ビルド、独自WITの追加を前提にせず、**標準3Dスケッチを経路の基準にする**案が有力。SolidCraftの編集画面で既存の点を動かし、関連する部材を再生成できる。経路に関する設定、接続規則の検査、部材構成の変更を通常のWasmプラグインに分担させる。これは調査後の提案であり、採用決定ではない。

標準スケッチの点を動かす場合、ドラッグの所有者はSolidCraft。RouteCraftが移動途中の全イベントを受け取り、独自の規則で確定を拒否する保証はない。その制御が必須の操作には、別ウィンドウのエディタか、明示的なプラグイン操作を用意する。

[従来の拡張API仕様](solidcraft-interactive-tool-api.md)のR01〜R12は目標として維持する。標準版に未実装の機能を、利用可能なAPIと取り違えないこと。実機のCLIと参照コミットが同一ビルドかは未確認。

## 1. 実機で確認した範囲

一時ディレクトリの新規テスト文書だけを使用。ユーザーの文書や起動中のGUIは操作していない。標準CLIのコマンド一覧は1,167件。以下はコマンド実行と保存後の再読込による検証で、GUI操作やWasmからの実行試験ではない。

| 試験 | 手順と結果 | 限界 |
| --- | --- | --- |
| T字フレーム | 3D線3本に10×10 mmの角棒を配置。分岐をX=100→120 mmに動かして別名保存。再読込した3ボディのX範囲は下表のとおり | 部材の切欠き、締結、干渉は未検証 |
| 固定端 | 同じスケッチで枝をZ軸に平行に拘束し、枝先も固定。分岐のX移動をソルバーが拒否 | 自動で曲がりは追加されない |
| 中空配管 | X方向100 mm、Z方向60 mmの2区間にsolid.pipeで外径10、肉厚1 mmを設定。末端のZを80 mmへ更新。前後ともスナップショットは1ボディ、6面、失敗0。形状のsizeが変化 | 規格エルボ、分岐継手、曲げ半径の妥当性は未検証 |
| フレーム断面 | 同じ2区間でframe.memberの角棒と20×10×1 mmの角形管を個別に試験。どちらも2ボディ、末端移動後に第2部材のsizeが変化。失敗0 | 一般のアルミ押出材や実ダクトの性能を保証しない |
| ケーブル | route.create → route.body → route.edit → route.list。外径8 mm、曲げ半径15 mm。Xを100→120 mmに移動すると再読込後のメッシュ最大Xが104→124 mmに追従 | route.* は順序付きアンカーを扱うケーブル機能。汎用の分岐グラフではない |
| 外部参照 | パラメータ駆動の直方体を100→120 mmへ変更して別名保存。元ファイルのハッシュは不変。両方を再読込しmodel.meshで寸法を確認 | 開いている文書とCLIの自動同期はない |

### T字の実測値

| 部材 | 移動前のX範囲（mm） | 移動後のX範囲（mm） |
| --- | --- | --- |
| 左の水平材 | 0〜100 | 0〜120 |
| 右の水平材 | 100〜200 | 120〜200 |
| Z方向の支柱 | 95〜105 | 115〜125 |

浮動小数の端数は丸めた。3本は独立したボディ。接続点が一致していても、端部が加工済みとは限らない。

### 再現手順

以下は実機試験の記録。空の作業ディレクトリで、最初の配列をcreate.json、次をmove.jsonとして使う。既存文書に対してそのまま実行しない。w1などは試験文書で発行されたIDであり、実際は生成結果から参照する。

```json
[{"command":"sketch.create3d","params":{"name":"Path"}},
 {"command":"sketch.line3d","params":{"points":[[0,0,0],[100,0,0],[200,0,0]]}},
 {"command":"sketch.line3d","params":{"points":[[100,0,0],[100,0,60]]}},
 {"command":"sketch.constraint.along_axis","params":{"axis":"z","line":"w3"}},
 {"command":"sketch.finish","params":{}},
 {"command":"frame.member","params":{"sketch":"Path","profile":{"kind":"bar","width":10,"height":10}}}]
```

```json
[{"command":"sketch.move3d","params":{"sketch":"Path","wire":"w1","index":1,"to":[120,0,0]}},
 {"command":"sketch.inspect","params":{"sketch":"Path"}}]
```

```powershell
solidcraft-cli run create.json --param-check strict --results --save a.sc
solidcraft-cli run move.json --in a.sc --param-check strict --results --save b.sc
```

a.scとb.scの双方に対し、作成結果のbodiesに含まれる名前を順にmodel.meshのbodyに指定する。positionsの各点の先頭成分の最小値と最大値を比較する。この試験ではルート直下なので部品座標と文書座標が一致する。

別試験でsketch.inspectのwire_constraintsにw1とw2、w1とw3の一致拘束、w3のZ軸平行拘束があることを確認した。同座標に置くだけで常に接続すると仮定せず、拘束を検査する。sketch.move3dのwireとindex、拘束用のw3.endは書式が違う。coincidentの入力にw1:1を与えた試験は拒否された。

## 2. 標準版の機能を組み合わせる

### A. 標準3Dスケッチと通常プラグイン（最初の推奨案）

1. ルートまたは対象部品の3Dスケッチを作成し、節点、線分、一致・方向・固定拘束を登録する。部品をまたぐ経路は座標系と参照先を明示する。
2. 直管・中空管はsolid.pipe、フレームはframe.member、必要に応じて断面をsolid.sweepで追従させる。矩形ダクトの曲がり、ねじれ、断面変換は個別検証が必要。
3. 利用者はスケッチ編集に入り、標準の軸矢印で点を動かす。[操作ガイド](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/book/src/guide/sketching.md#L542-L565)と[本体のドラッグ処理](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/crates/ui-egui/src/sketch3d.rs#L572-L700)で確認。完成ボディの選択だけで独自ハンドルが出る動作とは異なる。
4. プラグイン起動時にsketch.inspectで現状を読み、経路ID、拘束、部材対応を照合する。分岐追加や継手変更は明示的な操作として提案し、形状変更とstorage.setまたはstorage.patchを同じeditエントリで確定する。
5. **座標の正本はスケッチ**とする。プラグイン側には意味上の接続、部材規則、対応ID、形式版を記録する。標準編集はWasmの外で完了するため、次回起動時に分割・削除・参照切れを検出する。対応不明ならユーザーに再指定を求める。

[標準フォームの選択入力](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L1208-L1254)と[仮コピーによるプレビュー](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L1342-L1376)は数値変更や既存要素の選択に使える。通常フォームのプレビュー中にはファイルや追加のコマンドグループ権限を使えない。標準スケッチの移動と後続プラグインの変更は別のUndoになる。形状と独自データを必ず1回のUndoで変更する操作は、最初からプラグインのedit内に閉じる。

### B. 独自3Dエディタと標準Wasmプラグイン

専用のドラッグ、Tabによる経路切替、複数の変更をまとめた確定が必要な場合に使う案。標準版のまま動く可能性があるが、ライブ接続と一括確定の往復は未実証。

```text
RouteCraftの別ウィンドウ
  入力・拘束・候補切替・簡易3D・ローカル履歴
       ↓ 認証済みのローカル制御接続
SolidCraft 標準デスクトップのアクティブ文書
  読取 → 文書トークン取得 → 対象形状の取得
  確定 → plugin.run(expected_design, params) → 通常Wasmのedit
       → 部材と経路データを一括変更 → 再読込
```

- **接続**　[Control Protocol](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/control-protocol.md#L427-L501)はローカルTCPのJSON Lines。利用者が制御機能を有効にし、対象ウィンドウを確認する。認証情報はログやリポジトリに保存しない。MCPも利用できる。独立したCLIやheadlessセッションから開いた文書は別物。
- **読取**　[design-state.get-token](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L28-L74)を呼ぶreadエントリで開始時と取得後に同じトークンか確認する。document.revisionは監視用の数値であり、expected_designには使えない。タブ切替や再オープンでは対象を再確認する。
- **形状**　[model.mesh](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugin-runtime.md#L180-L193)は部品ローカルのmm座標。1ボディ8,192頂点・16,384三角形を超える場合は公差を調整するか、対象を絞る。複数配置は[occurrence.properties](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/crates/engine/src/schema/component.rs#L2342-L2376)の経路とワールド変換を適用する。大規模形状は保存版のexport-snapshotも候補。保存時点と現在の一致を確認する。
- **選択**　ドラッグ中は手元のメッシュを使い、必要な位置だけ[view.pick](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/mcp.md#L135-L144)にワールドレイを渡す。面インデックス単独を永続IDにしない。別画面のカメラ、非表示状態、対象部品を照合する。
- **監視**　[control.subscribe](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/control-protocol.md#L920-L1000)のdesign.changedは集約される。自作ハンドル用の連続入力ではない。配置や表示が変化した場合は再取得する。確定トークンだけでは未確定の部品移動や表示変更を捕捉できない。
- **確定**　開始時の文字列ペアを変更せずexpected_designに渡す。プラグインの承認と権限を確認し、編集先と参照を再検証する。stale_revisionなら上書きせず、再取得して再計算する。タイムアウト時は実行中か確認し、成功不明の変更を自動再送しない。
- **Undo**　[通常のプラグイン実行](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugin-runtime.md#L35-L59)と[文書ストレージ](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L2192-L2217)を使い、1回のeditで変更を完結させる。一般の[engine.batch](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/control-protocol.md#L722-L745)を1回のUndoと仮定しない。外部からの直接のstorage.setも不可。
- **制限**　[Wasmの権限](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugin-runtime.md#L100-L118)では任意のプロセス起動やネットワーク接続はできない。外部アプリ側から制御する。[実行上限](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugin-runtime.md#L215-L229)を考慮し、Wasmへはメッシュ全体を渡さず変更指示を送る。外部編集中の排他ロックは保証されない。

### C. ファイル交換と見送る案

制御接続を使わない場合は、保存した.scをCLIで別名出力して確認できる。簡易な検証や一括処理には有効だが、現在のタブやそのUndoには自動反映されない。ファイル権限を使う場合も、文書変更と外部ファイルの書込みを一体のトランザクションと扱わない。

[既存WIT](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/crates/craft-plugin/wit/plugin.wit)と[拡張計画](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L1418-L1425)では、任意の3Dオーバーレイとドラッグイベントを提供する公開worldは確認できない。[viewportのRFC](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/rfcs/0015-plugin-ui-workspaces.md#L439-L453)は草案である。[screen](https://github.com/tangency-labs/solidcraft/blob/860ba9eb006c48153305a80a8a9628790a81f41e/docs/plugins.md#L1671-L1677)は面上の映像用。UIへの入力注入や画面に重ねた透明ウィンドウは、確実な座標同期や取消を保証できないため標準案に含めない。

## 3. 旧仕様の見直しと次の検証

| 旧要件 | 標準版での扱い |
| --- | --- |
| R01〜R03、R05 | 標準スケッチ内は既存操作を利用。独自セッションやドラッグは別画面側。通常Wasmは都度起動 |
| R04 | 長時間の本体ロックは仮定しない。明示的なプラグイン実行と外部編集時の競合検出に分ける |
| R06〜R08 | 標準拘束とフォームプレビューは利用可能。独自候補、任意描画、連続入力には別画面が必要 |
| R09〜R11 | 既存の仮コピーと編集単位を利用。外部の編集中履歴は別管理。標準編集をまたぐUndo統合は未保証 |
| R12 | 接続と用途規則はRouteCraftに残す。標準操作だけで強制できない規則は明示的な検証・更新時に扱う |

### 判断を変える検証項目

1. **標準画面での実用性**　T字の中央をGUIでドラッグし、編集終了までのどの時点で部材が再生成されるか、Undo後に参照を再取得できるかを確認する。
2. **通常Wasmでの権限**　承認済みテスト環境で、スケッチ・部材変更とstorage.patchを1回で行い、失敗時の両方の巻き戻しとUndoを検証する。CLIで実行できることだけではWasmでの許可を保証しない。
3. **部材固有の形状**　中空配管の分岐、フレーム端部加工、矩形ダクトの曲がりを個別に検証する。接続の維持、肉厚、断面姿勢、干渉を測る。
4. **別画面が必要な場合**　テスト用文書で取得中のタブ切替、同一部品の複数配置、競合、切断、確定の二重送信を試す。競合した場合に誤った文書へ書き込まないことを合格条件とする。

標準スケッチでの直接編集が許容されるならAを先に検証する。独自ハンドルと候補の切替が初版の必須条件ならBの接続試験を優先する。どちらも本家へのPRを開始条件にしない。
