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

## 変更影響マップ

- 実質的な編集前に `.project/impact-map.json` を読み、変更予定pathに一致するruleを確認する。
- 同じ `project_id` の外部mapは、Private復旧台帳 `kazuki1729/claudeworks-recovery-ledger` の `impact/workspace-index.json` から解決する。
- targetは必ず確認するが、整合に必要な場合だけ編集する。編集不要の場合も、その根拠を検証結果へ残す。
- 新しいfileまたはrelationshipを発見した場合、その関係を発生させるsource repositoryのmapへ同じ作業内で追加する。
- `.project/impact-map.json` 自身も管理対象とし、map ID、path、外部関係を変更した場合は復旧台帳のworkspace indexも更新する。
- OURS Labs公開正本には内部用impact mapを置かない。OURSへの一方向の公開関係はこのPrivate mapが所有する。
- 完了前に復旧台帳の `scripts/validate_impact_maps.py` と `scripts/trace_impact.py` を使用し、対象repositoryと復旧台帳のpush・remote一致まで確認する。


## 公開時の日本語案内

`kazuki1729/ours-labs-management`の`docs/JAPANESE_PUBLICATION_POLICY.md`と`templates/JAPANESE_PUBLICATION_CHECKLIST.md`を公開・変更ごとに適用する。英語の概要・導入変更時は日本語への影響を確認し、固定原文・訳文hash・管理側コピーを追跡する。公開承認は別gate。
