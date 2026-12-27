# Aetherium — Launch Readiness Register

Last reviewed: 2026-12-27

This is an engineering readiness register, not a legal policy or legal advice. Statuses reflect a static review of the current repository and must be revalidated after backend integration.

## Current release gate

**Status: NOT READY FOR PRODUCTION.**

The app is still preview-only. Business writes fail closed, there is no dedicated Aetherium Supabase project connected, and the database schema and invitation function have not been deployed or integration-tested. Do not enter real customer, staff, invoice, payment, or financial records.

## Privacy, security and legal checklist

| # | Requirement | Current status | Required before launch |
|---:|---|---|---|
| 1 | Privacy policy | Not published | Write and publish a policy from the final verified data-flow inventory, processors, retention periods, and user rights. |
| 2 | Terms of service | Not published | Define service scope, account responsibilities, acceptable use, availability, liability, and termination with qualified legal review. |
| 3 | Cookie policy | Not published | Inventory cookies and browser storage after authentication/analytics are integrated; explain each purpose. |
| 4 | Cookie/consent banner | Not implemented | Determine consent requirements for the actual deployment jurisdictions and tracking technologies before adding a banner. |
| 5 | Refund policy | Not applicable to current preview; commercial model undecided | If paid plans or purchases are introduced, define cancellation/refund terms before accepting payment. |
| 6 | Form consent | Not launch-ready | Add purpose-specific notices and consent where required to every registration, invitation, contact, or data-submission form. |
| 7 | Data minimization | Incomplete | Review every database column and form field; collect only data necessary for defined business functions. |
| 8 | Analytics opt-out | No analytics SDK identified in the current frontend source; not runtime-verified | If analytics is added, document it, provide required consent/opt-out, and verify opt-out behavior. |
| 9 | Third-party embeds and dependencies | External dependencies present | The frontend currently loads Google Fonts, Lucide from unpkg, Chart.js from jsDelivr, and an Unsplash preview image. Review licenses, privacy disclosures, integrity/version pinning, availability, and self-hosting options. |
| 10 | Accessibility | Partially implemented | Complete keyboard, screen-reader, focus-order, reduced-motion, and assistive-technology testing. |
| 11 | Alt text | Partial | Audit every meaningful image and decorative image; provide useful alternatives or empty alt text as appropriate. |
| 12 | Color contrast | Not formally tested | Measure text, icons, borders, focus indicators, and states against WCAG 2.2 AA targets. |
| 13 | Keyboard navigation | Partial | Verify every workflow without a pointer, including dialogs, menus, tables, search, and validation errors. |
| 14 | Clear button labels | Partial | Audit icon-only controls, destructive actions, loading states, and accessible names. |
| 15 | No fake reviews | No review system identified in the current frontend | Keep testimonials, ratings, and customer claims out unless authentic, permissioned, and verifiable. |
| 16 | No unproven claims | Metadata corrected for preview state | Review all marketing copy, screenshots, release notes, and feature claims against shipped behavior. |
| 17 | Business details | Incomplete | Publish the responsible legal entity, contact channel, and required business disclosures for each market. |
| 18 | Image and asset licenses | Not fully verified | Record license/source/attribution for every bundled image, font, icon, and other third-party asset. |
| 19 | Local laws | Not reviewed | Obtain jurisdiction-specific review for privacy, consumer, employment, tax, invoicing, and cross-border data obligations in target markets. |
| 20 | Other legal risks | Not reviewed | Review data residency, backups, retention/deletion, breach response, subprocessors, exports, and contractual responsibilities. |

## Current frontend data-flow observations

Static source review of `index.html` found:

- `localStorage` keys for theme, language, and workspace identity/preferences. Workspace identity can include uploaded brand and profile images.
- External font requests to Google Fonts.
- External script requests for Lucide and Chart.js.
- An Unsplash image URL used for the social preview.
- No Aetherium Supabase client initialization or business-data persistence is currently connected.
- A fetch queue exists for future REST/Supabase requests, but this is not a substitute for server-side rate limiting.
- No analytics SDK was identified in this source review. This is not a network capture and does not prove that every runtime dependency is analytics-free.

## Production engineering gates

1. Provision a dedicated Aetherium backend only with explicit owner authorization.
2. Apply the SQL schema to a disposable project and run automated RLS/tenant-isolation tests.
3. Implement authentication, invitation acceptance, session lifecycle, and permission-aware controls.
4. Move business reads/writes to the authenticated backend; keep secrets server-side.
5. Add generic server-side rate limits, audit history, backup/restore, retention, and deletion workflows.
6. Test disconnect/reconnect behavior and verify that no business write is reported successful while offline.
7. Run accessibility, dependency, CSP, privacy, and security reviews against the release candidate.
8. Verify the portable executable on a clean Windows device, including WebView2, startup, persistence, network loss, and upgrade behavior.

## Evidence rule

A green CI build proves only that the configured checks and build completed. It does not prove legal compliance, production security, backend readiness, or business suitability.
