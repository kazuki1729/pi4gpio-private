# OURS Labs Pi4gpio公開正本再構築記録

## 目的と承認

- 対象: `https://github.com/ours-labs/pi4gpio`
- 利用者承認日: 2026-08-12 JST
- 承認内容: 旧公開リポジトリを削除し、洗浄済みtreeから同名Publicリポジトリをclean historyで再作成する。
- 目的: 過去commit、削除前blob、`v0.1.2` source archiveに残る個人環境情報を公開正本から除去する。

## 削除前の識別情報

| 項目 | 値 |
|---|---|
| GitHub database ID | `1327854724` |
| GitHub node ID | `R_kgDOTyV0hA` |
| 作成日時 | `2026-08-08T14:46:47Z` |
| visibility | Public |
| default branch | `main` |
| main commit | `65424f788a6b92a3d8422b8154cf3a5c61c4863e` |
| main tree | `2ba16ea4161b7ebdf0783b7ec55e5efc66e9ce4e` |
| `v0.1.2` tag object | `06e90832bb6bcbe15c1bbc811b0cf43f129b3d9a` |
| `v0.1.2` target commit | `84722820ac4f9bd64043c67d747045a24ecb2305` |
| contributor | `kazuki1729` |

旧公開mainはPrivate branch
`codex/archive-ours-public-before-clean-rebuild-20260812`へ同一commitでpush済みです。
旧`v0.1.2` tag objectとtarget commitも`kazuki1729/pi4gpio-private`に存在します。

## 削除前GitHub metadata

- Description: `A Raspberry Pi 4 GPIO, I2C, SPI, and UART access daemon with per-client resource arbitration.`
- Topics: `gpio`, `hardware`, `i2c`, `raspberry-pi`, `rust`, `spi`, `uart`
- Merge: merge commit、squash、rebaseを許可。auto-merge無効、merge後branch自動削除無効。
- Issues、Projects、Wiki: 有効。Issueは0件。
- Pull Request:
  - #1 `Add native protocol capability negotiation`: closed、未merge
  - #2 `Remove environment-specific operational material`: merged
- Release: `Pi4gpio 0.1.2` / `v0.1.2`
- Actions: 有効、全action許可、workflow default permissionはread、PR承認は禁止。
- CodeQL default setup: actions、python、rust、default query suite、weekly。
- Dependabot security updates、secret scanning、push protection: 有効。
- Private vulnerability reporting: 有効。
- Environment、repository webhook: なし。

### Repository ruleset

`Protect main`を`refs/heads/main`へactiveで適用していました。

- branch deletion禁止
- non-fast-forward update禁止
- Pull Request必須
- required approval 0
- review thread解決必須
- merge、squash、rebaseを許可
- OrganizationAdminは常時bypass可能

## 再構築手順

1. Private archive branch、旧tag、`git fsck --full`を確認する。
2. 旧公開mainの洗浄済みtreeだけから、Kazukiのidentityで単一commitのclean repositoryを作成する。
3. 個人環境、秘密情報、内部記録、AI支援表記、不要なGit metadataを監査し、Python testとGitHub CI相当検証を行う。
4. 旧`ours-labs/pi4gpio`を削除する。
5. 同名repositoryを一時的にPrivateで作成し、clean `main`だけをpushする。
6. CI成功後にdescription、topics、merge設定、ruleset、security設定を復元する。
7. Publicへ変更し、新しいclean commitを指す`v0.1.2` tagと一般化済みReleaseを作成する。
8. branch、tag、Release、Actions、PR、Issue、Review、Comment、Discussion、作者、禁止表記を公開後監査する。
9. Private開発正本と復旧台帳に、新しいrepository instanceとcommitを記録する。

## Rollback条件

次のいずれかが発生した場合、新しいrepositoryをPublicにしません。

- clean mainをpushできない。
- CIまたはCodeQLが失敗する。
- 個人環境、秘密情報、内部記録、AI支援表記が検出される。
- rulesetまたは必要なsecurity設定を復元できない。

削除後の再構築が途中で停止した場合は、新repositoryをPrivateのまま保持します。
旧履歴をPublicへ戻すrollbackは個人環境情報を再公開するため行いません。復旧に必要な旧履歴は
`kazuki1729/pi4gpio-private`だけから参照します。
