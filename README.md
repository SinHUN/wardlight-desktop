# Wardlight

Wardlight is an experimental Windows app that uses AI to help manual testers explore changes in a local Git repository. Choose a revision range and a testing focus to get suggested checks for observable behavior. When there is enough evidence, a check also shows the relevant commits and their authors.

During a review or handoff, the tester needs to know what changed, which flows may be affected, and what to try first. Wardlight helps turn changes, including those made with coding assistants, into a starting point for that conversation.

![Test guidance with suggested checks, result controls, and notes](wardlight_text_guidance.jpg)

*Suggested checks describe what to try and what to observe. Record a result and a note as you test.*

## How the analysis works

1. **Prepare the context.** Wardlight reads committed changes from the selected Git range and builds a size-limited context around the selected focus wards. The tester reviews that context and the provider destination before sending the request. [Ward types](ward-types.md)
2. **Check the response.** The model proposes checks and a map of affected features in a structured response. Wardlight validates the response and checks cited commit and diff evidence against the local repository. Contributor details come from Git metadata. The tester assesses whether the proposed checks fit the change. [Output validation](SECURITY.md#ai-processing--output-safety)
3. **Explore and record results.** In **Test guidance**, the tester can use each check's action and expected outcome and record a status and note. Checks with mapped features link to the **Feature map**. Saved analyses and notes can be reopened locally.

For example, a change to how the application handles repeated submissions might be introduced and reverted within a range. **Each commit** lets the model examine that history for regression risks that still matter in the final behavior.

<details>
<summary>Reviewing and running an analysis</summary>

![Review before sending dialog with the selected revisions, context, and provider](wardlight_analyze_review.jpg)

*Review the selected Git changes, prepared context, and provider destination before approving the request.*

![Analysis in progress with a cancel button](wardlight_analyzing.jpg)

*Wardlight analyzes the selected changes with your testing focus in mind. You can cancel the analysis while it runs.*

</details>

![Feature map showing connections between affected features](warlight_feature_map.jpg)

*The feature map shows how affected features relate. It helps testers spot shared behavior and choose representative scenarios, so they can focus their testing effort.*

*To build the map, Wardlight asks the AI model to examine how the affected features interact and describe those relationships explicitly.*

## Run on Windows

Wardlight targets Windows 11 x64 and uses the Evergreen WebView2 Runtime. The [Windows development guide](docs/development.md#setup) covers building from source and starting the desktop app.

## Start an analysis

1. Open a self-contained local Git repository with its own object store and select **New analysis**.
2. Choose a comparison and one or more testing focuses. Use **Add change context** to describe the change or tell Wardlight which workflows matter to your team.
3. Review the prepared context and destination, then approve the request. Use the resulting guidance alongside your team's required checks.

**Between revisions** accepts locally available commits, branches, and tags. **Last 7 days** and **Since a date** choose a baseline from the target's first-parent history using committer dates and include merged commits in the resulting range. **Show commits in range** lets you select an individual commit. **Combined result** uses the net diff and **Each commit** includes individual patches in one request. The commit list, date-based ranges, and **Each commit** support up to 100 commits. For larger spans, use **Between revisions → Combined result**, subject to diff and context limits.

With **Settings → Language**, choose English or Magyar for the interface and new analyses. Saved results retain their original text.

## AI providers

- **Codex CLI.** The default provider uses an existing ChatGPT sign-in and the plan's usage limits. Install Codex CLI `0.147.0` or a compatible newer version, then use **Settings → Check Codex sign-in**. [Codex CLI documentation](https://learn.chatgpt.com/docs/codex/cli)
- **LM Studio.** Start the local server with a model that supports structured output. Select **Settings → AI provider → LM Studio** and enter the model identifier. The default endpoint is `http://127.0.0.1:1234/v1/chat/completions`. [LM Studio structured output](https://lmstudio.ai/docs/developer/openai-compat/structured-output)
- **OpenAI-compatible API.** Select the API provider to use a Chat Completions endpoint with JSON Schema support. Use an approved HTTPS endpoint or loopback HTTP. API billing is separate from the Codex CLI sign-in.

The approved context goes to the configured provider. Wardlight stores reports and notes locally and uses the operating system credential store for optional API keys. [Repository and provider boundaries](SECURITY.md)

## Architecture and verification

The Rust core handles Git access, context preparation, provider calls, validation, and local persistence. The Tauri desktop layer handles native dialogs and credentials. React renders the workspace, feature map, and saved results. [Rust core](crates/wardlight-core) · [Desktop integration](src-tauri) · [Frontend](src)

Automated checks cover Git context preparation, provider request and response handling, and reopening saved results. They use synthetic repositories, controlled HTTP responses, and a fake Codex CLI. The LM Studio adapter is tested with controlled loopback responses. The Windows workflows also cover executable packaging, native commands, and credential storage. [Builds and checks](docs/development.md#ci-workflows)

[Project principles](wardlight-project.md) · [Dependency decisions](DEPENDENCIES.md) · [Roadmap](roadmap.md)

## License

Wardlight is licensed under the [MIT License](LICENSE).
