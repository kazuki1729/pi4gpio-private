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

## 実行結果

- 旧repository ID `1327854724`との一致を削除直前に再確認し、削除後に同URLが取得不能であることを確認した。
- 同名repositoryをPrivateで再作成した。新repository IDは`1331105341`で、旧IDとは異なる。
- clean root commitは`e62ebac21215ae6fa1b3267253a5e78f15788426`、treeは`2ba16ea4161b7ebdf0783b7ec55e5efc66e9ce4e`、作成者名は`kazuki1729`である。
- 最初のCI run `31510091786`でRust check、Python 3.9、Python 3.12がすべて成功した後にPublicへ変更した。
- CodeQL default setupはactions、python、rust、default query suite、remote threat model、weeklyとして復元し、初回run `31510337944`が成功した。
- 新しいannotated tag `v0.1.2`のobjectは`3e5abf35f4c18b2e128570e0ad34a178400c84f6`、targetはclean root commitである。
- Release `Pi4gpio 0.1.2`を`https://github.com/ours-labs/pi4gpio/releases/tag/v0.1.2`へ再作成した。
- main保護ruleset `Protect main`をID `20704082`で復元した。
- Dependabot security updates、secret scanning、push protection、private vulnerability reportingを有効化した。

## 公開後CodeQL指摘への対応

初回CodeQLは`.github/workflows/ci.yml`のworkflow権限未明示をmedium warningとして2件検出した。
公開正本へ直接修正せず、Private開発正本のPR #5で`permissions: contents: read`を追加し、RustとPythonの全CI合格後にmergeした。
Private側のmerge commitは`c16ffbb63d77f9e9f6b8a588ba26ab41f8447dd8`である。

公開側には同じ3行だけを英語PR #1で昇格し、squash mergeした。最終mainは
`7d0831a64553bcddbdc26cf11939fddc3611fefa`である。merge後のCI run `31511515608`と
CodeQL run `31511515313`はともに成功し、open CodeQL alertは0件になった。2件の指摘はdismissではなくコード変更によりfixedとなった。

## 最終監査

- branchは`main`のみ、tagは`v0.1.2`のみである。
- 公開履歴はclean root commitと公開可能なworkflow権限修正だけで構成される。
- 公開PRは英語のPR #1のみで、Issue、Discussionはない。
- contributor、commit authorは`kazuki1729`である。
- tracked file 43件を対象とした個人環境情報、秘密情報、内部専用path、AI支援表記の検出はすべて0件である。
- secret scanning open alertは0件、CodeQL open alertは0件である。
- 認証情報を使わない`git ls-remote`でHEAD、main、tagを取得できることを確認した。
- ローカル`pi4gpio`のmainを新公開mainへ同期した。旧mainは`legacy/ours-public-before-clean-rebuild-20260812`、旧tagは`archive/v0.1.2-before-clean-rebuild-20260812`として保持した。

## 第三者向け精査と2回目の再構築

### 不合格の原因

2026-08-12 JSTに公開source、文書、GitHub metadataを第三者の視点で再精査した。公開treeの文章は個人向けではなかったが、公開mainの親履歴を追跡すると、公開Pull Requestのmergeを通じてPrivate開発commitへ到達できる状態を確認した。tree scanだけでは検出できず、公開branchの親commitを含む全到達可能履歴の検査が不足していたことが原因である。

この状態では、削除済みの個人環境記録、Private用の日本語commit message、公開を意図しない作者metadataがGit履歴から取得可能であるため、公開基準を不合格とした。旧repository instance ID `1331105341`は削除し、同URLを新instanceとして再作成した。

### 第三者向け文書の修正

- `README.md`で、Release `0.1.2`の機能と現在の`main`にだけ存在する未Release機能を分離した。
- `docs/CAPABILITIES.md`へ未Releaseのversion/capability negotiationを明記した。
- `protocol/NATIVE_PROTOCOL.md`から未確定の将来protocol記述を除去し、support matrixがpigpiod互換性を主張しないことを明確化した。
- `protocol/pigpio-command-support.json`の曖昧な`generated_claim`を`compatibility_claim: none`へ置換し、contract testを追加した。

Private PR #11をmain `99a53c218ca67c74c122945b85b079c1f11d9234`へmergeした。Private CI run `31586202806`とPrivate運用試験run `31586202998`は成功した。

### 新しい公開識別情報

| 項目 | 値 |
|---|---|
| GitHub database ID | `1331897832` |
| clean release commit | `512b2441ac7f2bce2ed0d1ef52da3b98115c1767` |
| clean main commit | `20a89ec473044d27dfe63119d48216ae69be2b41` |
| `v0.1.2` tag object | `d31481dbdee21950b4d27d1caa9ee994de781f9f` |
| release tree | `2ba16ea4161b7ebdf0783b7ec55e5efc66e9ce4e` |
| main tree | `43407f0c8eb9b4eeb337088f7db7629f42b9a1eb` |
| author / committer / tagger | `kazuki1729 <277718447+kazuki1729@users.noreply.github.com>` |

release treeは直前の公開`v0.1.2`と一致し、main treeは第三者向け修正後の公開候補と一致する。履歴はrelease rootと、その直系子であるM0 commitの2件だけである。

### 再発防止

- 公開昇格commitは公開mainだけを親に持つことを、push前に`git log --all --format`と`git rev-list`で確認する。
- Private commitを公開remoteへ直接pushせず、許可済みblobを公開main起点のworktreeへ反映する。
- tree内容のscanに加え、全branch、tag、PR refを含む到達可能commitの作者、committer、message、親関係を監査する。
- 公開後は認証情報を使わないfresh cloneを作り、到達可能commit数とremote refを再確認する。

### 最終検証

- 匿名HTTPS fresh cloneでHEADとmainが`20a89ec473044d27dfe63119d48216ae69be2b41`に一致した。
- 到達可能commitは2件、branchは`main`だけ、tagは`v0.1.2`だけである。
- PR、Issue、Review、各種Comment、Discussion、deploymentは0件、Releaseは一般化済み`v0.1.2`だけである。
- 公開sourceの日本語、個人環境、内部運用、禁止されたAI支援表記、公開source内メールアドレスは0件である。
- fresh cloneのPython client test 8件とprotocol contract test 1件は成功した。
- CI run `31587446301`、CodeQL run `31587475601`は成功した。CodeQL言語はPythonとRustである。
- Code scanning、secret scanning、Dependabotのopen alertはいずれも0件である。
- main保護ruleset、Dependabot security updates、secret scanning、push protection、private vulnerability reporting、weekly CodeQLを復元した。

再作成により、旧commit SHAおよびGitHub生成source archiveのchecksumは無効になった。既存利用者が旧SHAまたはchecksumを検証値として固定している場合は、新しい`v0.1.2` tag object、target commit、archive checksumの再取得が必要である。内容の同一性だけではcommit SHAやarchive checksumは維持されないため、Release利用者向けの変更通知ではこの点を省略しない。
