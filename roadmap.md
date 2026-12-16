# Roadmap

The current focus is on improving the desktop workflow for manual exploratory testing.

## Analysis and providers

- Evaluate the relevance and usefulness of the suggested checks on varied changes, including refactors, merges, and reversions.
- Evaluate the guidance produced by local models through LM Studio and explore other provider options, including Claude.
- Improve how testers see what evidence informed a check and where the analysis is uncertain.

## Testing workflow

- Make it easier to select the changes and testing focuses that matter for a review.
- Improve navigation between a suggested check, the feature map, and related commits.
- Explore focus presets and project-specific ward configurations. [Current ward types](ward-types.md)

## Longer-term ideas

- Bring hosted pull requests and their testing context into the analysis.
- Connect Git changes to team-provided descriptions and tickets so testers can find the context they need for a handoff.
- Explore release-level guidance and draft release summaries for different audiences.

Windows 11 x64 is the current delivery target. Windows installers, Store distribution, and browser or Docker deployment remain deferred. [Build from source](README.md#run-on-windows)
