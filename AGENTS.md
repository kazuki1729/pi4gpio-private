# Pi4gpio Private開発正本

このリポジトリは、Pi4gpioの下書き、開発途中成果物、内部設計、進捗、公開前監査、
復旧可能な開発履歴を管理するPrivate正本です。

## 公開境界

- 日常の開発branch、commit、Issue、Pull RequestはこのPrivateリポジトリで管理する。
- `ours-labs/pi4gpio`へ開発途中のbranchやcommitを直接pushしない。
- 公開候補は`.public-export-allowlist`を起点に選び、秘密情報、個人環境情報、内部記録、
  AI支援表記、Private専用fileがないことを監査する。
- 公開には検証済みcommitから作った洗浄済みsnapshotまたはclean historyを使用する。
- 公開用の自然言語は英語、Privateの設計・進捗・監査・復旧文書は日本語で記述する。
- `AGENTS.md`、`PRIVATE_DEVELOPMENT.md`、`docs-private/`、`.public-export-allowlist`は
  Private専用であり、OURS Labsへ公開しない。

## 運用リポジトリとの分離

- 配備、monitor、長期検証、実host・service・path、incidentは
  `kazuki1729/pi4gpio-operations`を正本とする。
- このリポジトリへ運用中のcredential、raw log、monitor stateを保存しない。
- 公開可能な再現用benchmarkを作る場合は、環境を匿名化し、再現手順とfixtureを含める。

## 公開前の必須確認

1. Private側の対象commitで全testを実行する。
2. allowlist外fileがexportへ混入していないことを確認する。
3. 全branch、tag、Release、Actions、PR、Issue、Review、Comment、Discussion、descriptionを監査する。
4. 秘密情報、個人環境情報、内部記録、AI支援表記が0件であることを確認する。
5. 公開後に同じ監査を再実行し、Private復旧台帳へcommit IDと結果を記録する。
