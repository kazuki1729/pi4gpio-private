# Claude Code entrypoint

最初に `AGENTS.md` を完全に読み、その後 `.project/impact-map.json` を読んでください。

実質的な変更では、Private復旧台帳 `kazuki1729/claudeworks-recovery-ledger` の
`impact/workspace-index.json` を経由して同じ `project_id` の外部mapも確認します。
影響先を無条件に編集せず、意味的整合が必要な場合だけ更新してください。

新しいfileまたはrelationshipを発見した場合は、変更元repositoryのimpact mapへ追加します。
impact map自身の変更はworkspace indexの確認を必要とします。OURS Labsには内部用impact mapを作成しません。

GitHub連携判定、Private/OURS分離、言語境界、秘密情報、同一作業内pushの規則は `AGENTS.md` とPrivate復旧台帳に従ってください。
