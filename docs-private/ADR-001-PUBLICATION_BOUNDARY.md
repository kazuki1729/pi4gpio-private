# ADR-001: Private開発正本から洗浄済み公開正本へ昇格する

- 状態: 承認済み
- 日付: 2026-08-11
- 決定者: kazuki1729

## 背景

従来の`ours-labs/pi4gpio`には、再利用可能な実装と、Week09固有の運用記録、実path、
service名、日付付きbaseline、公開前の30日検証情報が同じ履歴に含まれていました。
公開repoを日常開発にも使うと、未完成状態や個人環境情報が公開metadataへ残ります。

## 決定

`kazuki1729/pi4gpio-private`を開発正本、`kazuki1729/pi4gpio-operations`を運用正本、
`ours-labs/pi4gpio`を公開正本とします。公開はPrivate側の検証済みcommitから、
deny-by-default allowlistに従って作る洗浄済みsnapshotまたはclean historyに限定します。

## 比較した案

### A. `pi4gpio-operations`へ開発中codeも置く

- 利点: repository数が増えない。
- 欠点: 実環境運用証拠とsource developmentが混在し、権限・履歴・公開抽出が複雑になる。

### B. OURS Labsでそのまま開発する

- 利点: public contribution workflowが単純。
- 欠点: 下書き、失敗、個人環境情報、公開前metadataが即時公開され、今回の目的に反する。

### C. Private開発repoを独立させる

- 利点: 下書きと完全履歴をPrivateで保持し、運用証拠とも分離できる。公開時に最小成果物だけを選べる。
- 欠点: PrivateからPublicへの昇格手順と二つのremoteの管理が必要。

## 結果

案Cを採用します。公開手順は多少増えますが、公開範囲、復旧性、開発自由度を同時に
満たします。公開側へ直接feature branchを作る運用は廃止します。
