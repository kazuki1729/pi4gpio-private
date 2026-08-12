# Pi4gpio非公開開発運用

## 三層構成

| 正本 | 用途 | 言語 |
|---|---|---|
| `kazuki1729/pi4gpio-private` | 下書き、開発、内部設計、公開前監査 | 日本語中心 |
| `kazuki1729/pi4gpio-operations` | 配備、監視、長期検証、インシデント | 日本語 |
| `ours-labs/pi4gpio` | 監査済みcode、test、一般化文書、再現可能benchmark | 英語 |

## 開発の流れ

1. feature branchをこのPrivate repoで作成する。
2. code、test、内部判断、未完成の実験をこのrepoへcommit・pushする。
3. hardware運用証拠が必要な場合は、raw evidenceを`pi4gpio-operations`へ保存し、
   Private開発側には公開可能な結論または匿名化fixtureだけを戻す。
4. release候補commitを固定し、`.public-export-allowlist`から公開snapshotを作る。
5. public boundary・secret・metadata・license・testを監査する。
6. `ours-labs/pi4gpio`へ英語の公開成果物だけを反映する。

## 2026-08-11保存確認

公開整理前に、旧公開repoの次のrefをこのPrivate repoへ保存しました。

- `main`: `d9ee7faf1576e7a509e09fddc2646b93c5b670f7`
- `feature/protocol-capabilities`: `39c0380c749bdee49a316acdd0f3649564cf6679`
- `v0.1.2`: `06e90832bb6bcbe15c1bbc811b0cf43f129b3d9a`
- `main` tree: `9d2c686f4b173e5df1734dce4b1c939832246a8c`

公開側とPrivate側でrefとtreeが一致し、別folderへのcloneと`git fsck --full`が成功しました。
この保存点により、公開treeを整理しても旧code・開発履歴・検証資料を復元できます。

## 2026-08-12公開正本再構築

利用者は、旧公開履歴と`v0.1.2` source archiveに残る個人環境情報を除去するため、
`ours-labs/pi4gpio`の削除・同名再作成を承認しました。削除前状態、Private保存、
rollback条件、再構築設定は`docs-private/PUBLIC_REBUILD_20260812.md`を正本とします。

再構築は完了しました。新しい公開repository IDは`1331105341`、最終mainは
`7d0831a64553bcddbdc26cf11939fddc3611fefa`です。公開後CodeQL指摘はPrivate PR #5で先に修正・検証し、
公開PR #1へ昇格しました。詳細な検証結果と旧履歴の退避先は上記再構築記録を参照してください。
