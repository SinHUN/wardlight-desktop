# Wardlight project principles

Wardlight helps manual testers understand what changed, identify where to explore, and share what they find. Quality is a shared responsibility. When a defect slips through, the team can examine the information available to testers and what made the defect hard to catch.

## Exploratory testing

- Start from observable actions and outcomes across interfaces, APIs, jobs, and integrations.
- Suggest a small number of checks with a clear action, an expected outcome, and a reason. Represent shared behavior with a single check where the evidence supports it.
- Show uncertainty when it affects a testing decision. Some changes warrant no additional checks. The team's required checks still apply.
- Use the feature map to explain functional relationships relevant to the change. A map should complement the testing guidance.
- Use attention percentages as relative priorities within one set of checks. Testers decide where to spend their time.

## AI analysis

- Base each analysis on the selected Git changes, focus wards, and approved context.
- Validate the response before presenting it. Check source references against local Git evidence and omit unsupported associations.
- Keep the tester in control of the request and its destination. Keep saved notes and results available locally for subsequent reviews.
- Evaluate guidance by whether a tester can understand the change, act on the proposed checks, and avoid redundant work.

[How the analysis works](README.md#how-the-analysis-works) · [Ward types](ward-types.md) · [Security](SECURITY.md)
