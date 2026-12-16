# Ward types

**Ward type** is Wardlight's product term for a testing focus or a category of change that shapes the explanation, recommendations, and functional map. It brings the existing focus checkboxes, refactor handling, and environment notices into one vocabulary.

## Testing approach

Wardlight uses code changes and internal relationships to guide manual exploratory testing. Recommendations and functional maps use a **black-box perspective**, focusing on externally observable actions and outcomes. A human tester can adapt these starting points while exploring the system; executing checks and verifying their results remain with the tester.

## Focus wards: what the user chooses

The current checkboxes select the focus wards for an analysis. At least one must be selected. Testing hints stay within the chosen focuses; selecting more focuses does not launch separate AI requests.

| Current checkbox | What it asks Wardlight to consider |
| --- | --- |
| Functional flows | Main user or business journeys and meaningful regression risks. |
| Layout & appearance | Visual changes, layout, and screen sizes when a UI exists. |
| Interactions | Navigation, focus, actions, and visible states when a UI exists. |
| Deeper behavior | Error paths, edge cases, state changes, and complex observable behavior. |
| Non-functional | Relevant performance, stability, and accessibility concerns supported by the available context. |

These focuses apply to the actual system being reviewed. Wardlight must not invent screens for an API or generate checks merely to fill every selected category.

## Change wards: how the selected change affects testing

These categories are identified within the existing analysis; they are not additional checkboxes. The assessment considers changed behavior rather than diff size, file count, or a commit's claim to be a refactor.

| Ward type | Current handling |
| --- | --- |
| Internal rearrangement / refactor | No identified change in use. May justify no additional checks and an empty map, or a narrow sanity check for a specific integration risk. |
| Behavior change | Focus recommendations on changed observable actions, outcomes, and relationships. |
| Mixed changes | Explain internal-only portions separately, including portions of a mixed commit. Keep them out of the recommendations and map unless a concrete check is justified. |
| Uncertain impact | Explain the relevant evidence gap. Allow no specific checks when a useful one cannot be justified, rather than falling back to a broad generic test list. |

### Refactor handling

- No additional checks means zero hints and an empty change-specific map.
- A sanity scope allows one or two justified checks, with at most four mapped features and four relationships. Each check needs an action, an observable outcome, and a reason.
- In mixed/sanity results, mapped features must belong to the actual checks. A large internal rearrangement must not create an inventory of the whole system or obscure a small real behavior change.
- Internal-only explanations are separate and collapsible, with validated commit references when available.

Wardlight does not build or start the analyzed project. A successful build/startup is a condition to establish separately, not a result inferred from the diff. Existing mandatory core and smoke checks continue to apply; ward advice concerns additional checks for this change.

## Environment wards: facts worth mentioning separately

Environment wards can accompany any focus or change assessment. They do not enable unchecked testing focuses. A version change alone must not create a large graph or an unrelated test plan.

| Ward type | Examples of relevant information |
| --- | --- |
| External dependency / third-party SDK | The declared component name and previous → current version or constraint. Names are not limited to an SDK whitelist. |
| Platform support | A declared application support minimum, such as an OS requirement, distinguished from a test/build target. |
| Runtime requirement | A changed runtime requirement with relevance to running or installing the system. |

There are at most three notices per analysis. Duplicate declarations are grouped; routine build-tool changes, transitive churn, and unrelated app release-number changes should not flood the tester's view.

### Evidence and testing tips

Names, old/new values, and commit references are checked against numbered lines in the approved diff. External dependency identifiers must match the supplied declaration. A role inferred from the available code or declarations requires supporting line references before a notice can link up to two existing testing hints.

An unknown role remains information-only. No online changelog research is performed, and a version number does not establish breaking changes, bug fixes, security improvements, or upstream compatibility. Evidence checks verify source references; they do not prove the model's interpretation of behavior.

### Input coverage and limits

Source and common project declarations are eligible, including Xcode, Gradle, and .NET project files. Supported npm lockfile v2/v3 changes expose only declared direct dependency names and installed versions. SwiftPM `Package.resolved` v1–v3 exposes only pin identities and versions/revisions. Registry URLs and complete npm transitive trees are excluded; malformed/unsupported lockfiles have no raw-text fallback. Other lockfile formats remain excluded.

All [security](SECURITY.md), privacy, and context-size boundaries still apply. Recognizing arbitrary package names does not mean every configuration format or component role can be understood reliably.

## Combining wards and retaining results

A user might select Functional flows and Deeper behavior, while the same analysis identifies a refactor and an SDK update. Internal-only changes and information-only notices stay separate from the actual checks. All of this uses the same bounded AI request, without hidden per-ward calls or a separate research step.

Saved reports retain their original advice and notes.

Combined result considers net changes between the selected revisions. Each commit also examines intermediate changes to understand risks in the final behavior; reverted or superseded functionality does not automatically need its own checks. Reused Functional Maps come from an earlier primary analysis with matching focus wards and are supplied with their original comparison scope, separately from current Git evidence. New reports identify their instruction versions and effective context by hashes without saving source snippets.

## Testing guidelines and project context

Use **Settings → Testing Guidelines** for preferences that apply to all repositories and **Project Context** for information about the selected repository. Save instructions to store the fields locally. Nonempty fields appear in the analysis preview and guide the selected focus wards. To remove the text, use **Reset** and save.
