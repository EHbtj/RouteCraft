# 試作版の検証記録

2026-12-15 ｜ [試作版のソースと手順](../plugin/README.md) ｜ [実行と配布の設計案](runtime-distribution.md) ｜ [保存と再編集の設計案](persistence.md)

設計案の未確認点のうち、実際のプラグインで確かめられるものを、最小の試作版（0.0.1）で確かめた記録である。環境は Windows、SolidCraft 0.64.0 の `solidcraft-cli`。**GUIでの確認は未実施**で、[確認手順](../plugin/README.md#guiでの確認手順)を用意した段階である。

## 1. 試作版の範囲

| 操作 | 種類 | 内容 |
| --- | --- | --- |
| `refresh` | 読むだけ | 文書内データと形状を照合し、パネルに表示 |
| `register-section` | 編集 | 簡略・実断面の2スケッチを1つの断面として登録 |
| `create-member` | 編集 | 3Dスケッチの線に部材を作る。突き当て（none）・留め切り（mitre） |
| `to-simplified` / `to-detailed` | 編集 | 選択した部材グループ（なければ全体）を切り替える |

使う命令は `storage.get`、`storage.set`、`document.inspect`、`timeline.inspect`、`timeline.edit`、`frame.member` の6つ。権限（命令グループ・フォルダ）は求めない。コンポーネントの大きさは約140 KB。

STL取り込み、部材表、トリムの付け替え、選択欄での線の選択は対象外。

## 2. 確かめたこと

| 項目 | 結果 | 確かめ方 |
| --- | --- | --- |
| 0.64.0 でプラグインとして読み込めるか | 読み込めた。`commands@0.2`・`storage@0.1`・`ui@0.1` が付与された | `plugin check`、`plugin.install`（一時フォルダ） |
| 部材の作成と文書内データの更新が1回のUndoにまとまるか | まとまった。Undo 1回で部材のフィーチャー・ボディと文書内データの部材グループが両方消え、Redo 1回で両方戻った（履歴名は「Run Plugin」） | CLIの `plugin.run` → `edit.undo` → `edit.redo` |
| 断面切替で留め切りの形と部材名が保たれるか | 保たれた。L字の留め切りを穴付き断面にすると体積が180,000→172,303 mm³、135,000→129,227 mm³（穴φ7の断面積×長さ分）。部材名・切断位置は変わらない | 自動試験 `to-detailed-all` |
| 選択した部材だけを切り替えられるか | 切り替えられた（パネルの選択を `row` で受ける） | 自動試験 `to-detailed-selected` |
| 切り替えられない部材が含まれると全体を中止するか | 中止した。状態不一致の部材が含まれると、何も変えずにエラーを返す | 自動試験 `to-detailed-aborts-on-mismatch` |
| 対象外の部材が参照切れでも、選んだ部材は切り替えられるか | 切り替えられた | 自動試験 `to-detailed-selected-ok-despite-deleted` |
| 保存して開き直した後もIDの対応が保たれるか | 保たれた。`.sc` に保存した文書を新しいセッションで開き、照合がすべて「正常」 | 自動試験はすべて保存済みの `.sc` から始まる |
| 文書内データの保存場所 | `.sc` の中の `plugins/routecraft/data.json`。版と形式は `meta.json` に入る | 保存した `.sc` の中身 |
| 実行時間 | 1操作あたり約0.1〜0.4秒（部材4本の文書） | `plugin test` の表示 |

自動試験は15件で、すべて成功した（`solidcraft-cli plugin test routecraft --require-cases`）。

## 3. 設計に影響する発見

1. **断面の切替は `timeline.edit` でよい**　`{"feature": 番号, "set": {"profile.sketch": スケッチの番号}}` で切り替わる。スケッチの名前を渡すと拒否されるため、番号に変換してから渡す。`timeline.redefine` で全パラメータを渡し直す必要はない。
2. **照合は2＋G回の呼び出しで済む**　`document.inspect`（`timeline: "summary"`）で全フィーチャーの番号・名前・種類・エラーを1回で読み、存在する部材グループだけ `timeline.inspect` で定義を読む。存在しないフィーチャーを `timeline.inspect` で問い合わせる必要がない。
3. **フィーチャーの種類名が命令によって違う**　`document.inspect` は `FrameMemberFeature`、`timeline.inspect` は `frame_member` を返す。両方を受け付ける必要がある（最初の試作ではこれで全部材が「参照切れ」と誤判定された）。
4. **操作の名前に下線は使えない**　英小文字・数字・ハイフンのみ（`create-member` など）。
5. **パネルのテキスト部品は固定の文字しか出せない**　照合の結果などを出すには、読み取り専用のフォーム欄（`form`）に値を入れる。
6. **WITの読み込みには wit-bindgen 0.57 系が必要**　0.41 では `series-1` のような名前を読めずにビルドに失敗した。SolidCraft 0.64.0 自身が使う版（0.57.1）に合わせた。
7. **CLIのスクリプトからは `routecraft.<操作>` で呼べない**　`plugin.inspect` で得た承認ハッシュを付けて `plugin.run` で呼ぶ。試験用文書の作成（`tools/make_fixtures.py`）はこの方法で行う。

## 4. まだ確かめていないこと

1. GUIでのインストール画面、パネルの表示、日本語の表示、複数選択の操作感、エラー時の表示。
2. GUIでのUndo（Ctrl+Z）が、CLIの `edit.undo` と同じく1回で戻るか。
3. 切替の途中（2つ目以降のグループ）で `timeline.edit` が失敗したときに、先に切り替えたグループも元に戻るか。資料では「失敗した実行の変更はすべて破棄」とあるが、試験ケースを作れていない。
4. トリム付きのT字で断面を切り替えたときの動作（試作はトリムを作らない）。
5. 部材200本規模での呼び出し回数と時間。
