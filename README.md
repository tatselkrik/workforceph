<p align="center">
  <img src="docs/design/workforce-suite-banner.svg" alt="WorkforcePH — HR operations, payroll and employee self-service" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/HR%20source-1.0.0--beta.39-5E48AC?style=flat-square" alt="HR source 1.0.0-beta.39">
  <img src="https://img.shields.io/badge/desktop-Windows-2474ab?style=flat-square" alt="Windows desktop">
  <img src="https://img.shields.io/badge/employee-Android%208%2B-3b8067?style=flat-square" alt="Android 8 and later">
  <img src="https://img.shields.io/badge/core-Rust-a75b40?style=flat-square" alt="Shared Rust core">
  <img src="https://img.shields.io/badge/distribution-public%20source-576875?style=flat-square" alt="Public source distribution">
</p>

<p align="center">
  <strong>HR operations, dedicated payroll and everyday employee services.</strong><br>
  Three applications share the same company records, with access shaped by each person's responsibilities.
</p>

<p align="center">
  <a href="#the-apps">The apps</a> ·
  <a href="#application-tour">Application tour</a> ·
  <a href="#installation-and-updates">Install</a> ·
  <a href="#developer-setup">Developer setup</a> ·
  <a href="#documentation">Documentation</a>
</p>

![WorkforcePH HR overview in the light theme, using fictional demonstration records](docs/screenshots/workforceph-hr/hr-overview.png)

<p align="center"><sub>Actual native application preview · Fictional demonstration data · Light and dark themes</sub></p>

## The apps

| Application | For | Workspace | Source |
| --- | --- | --- | --- |
| **WorkforcePH HR** | Administrators, HR staff and assigned managers | People, hiring, time and leave, employee services, development and reporting | [1.0.0-beta.39 · Source](Cargo.toml) |
| **Workforce Payroll** | Payroll Officers and Administrators | Pay preparation, independent approval, payslips, receipts and statutory review | [1.0.0-beta.1 · Source](https://github.com/tatselkrik/workforceph/releases/tag/payroll-v1.0.0-beta.1) |
| **Workforce Employee** | Employees, including staff viewing their own records | Attendance, leave, approved payslips, requests, profile and device alerts | [1.0.0-beta.2 · Source](https://github.com/tatselkrik/workforceph/releases/tag/employee-v1.0.0-beta.2) |

Each company installation uses its own packaged Supabase configuration. Users sign in to their company account without selecting a database or company. The three apps share that deployment; a different company receives a separate deployment.

The apps advance independently. Source snapshots are public; company-configured installers and APKs stay local to the deployment operator.

## Core capabilities

| Area | Included workflows |
| --- | --- |
| **People and employment** | Employee directory, reporting relationships, organization chart, contact and emergency details, employment history, contracts, attachments and digital 201 files |
| **Hiring and separation** | Applicants, résumés, interviews, feedback, offers, onboarding and exit/clearance tracking |
| **Time and leave** | Shift schedules, breaks, attendance corrections, overtime requests, holidays, workweeks, half-days, dated policies, balances and approval chains |
| **Learning and performance** | Goals, appraisals, feedback, learning records, certifications and career plans |
| **HR services** | Confidential employee-relations cases, routed employee requests, benefits eligibility, enrollments and dependents |
| **Payroll** | Salaries, allowances, deductions, Philippine premium calculations, cutoff payroll, 13th-month pay, annual-tax review, payments, final pay and linked amendments |
| **Reports and exchange** | Scoped attendance/leave reports, workforce and leadership summaries, configurable columns, bounded CSV/XLSX imports and exports |

Access is enforced through protected server permissions. Confidential cases, payroll administration and employee self-service retain separate scopes even though they share the same deployment.

## Application tour

These app previews use **fictional demonstration data**.

### WorkforcePH HR

Start with **Overview → Customize**. Move **My work today** above the daily totals, put approvals first or hide sections you rarely use. Your account keeps its layout on this PC. You can restore the original view at any time.

<details>
<summary><strong>Customize your Overview</strong></summary>

![WorkforcePH HR layout editor with section visibility and ordering controls](docs/screenshots/workforceph-hr/hr-customize.png)

</details>

Select a row in **Employees → Directory** to check the employee’s role, manager, location and annual leave balance. Use the arrows to compare records without leaving your results. Staff with personnel access can open the editor, documents or employment history from the same panel.

Pin employees you return to often, or use **Recent** to pick up where you left off. Press **Ctrl+K** to see up to five shortcuts from any HR workspace before typing a search.

![WorkforcePH HR showing Jamie Santos in Quick view beside the employee directory](docs/screenshots/workforceph-hr/hr-quick.png)

Choose **Activity** in Quick view or the employee record to see recent changes in company time. Administrators and HR Generalists can narrow the timeline to employment changes, documents, leave, attendance or shifts and focus on the last 30 or 90 days.

![A fictional employee’s activity grouped by day, with filters for the type of event and date range](docs/screenshots/workforceph-hr/hr-activity.png)

<details>
<summary><strong>Pinned employees and directory filters</strong></summary>

![Pinned employees in WorkforcePH HR](docs/screenshots/workforceph-hr/hr-pinned.png)

![WorkforcePH HR employee directory, filters and Tools menu](docs/screenshots/workforceph-hr/hr-employees.png)

</details>

<details>
<summary><strong>Company sign-in — existing account and familiar branding</strong></summary>

![WorkforcePH HR sign-in with circular company branding and beta version](docs/screenshots/workforceph-hr/hr-signin.png)

</details>

<details>
<summary><strong>Draft templates — onboarding, interviews and service requests</strong></summary>

Choose **Templates** in a new draft to preview wording before applying it. Each form has four built-in choices. **Keep as template** lets you reuse your own wording during the session. Review the people, dates and final text before saving.

![Interview scheduling with an initial screening brief ready to preview](docs/screenshots/workforceph-hr/hr-interview.png)

</details>

<details>
<summary><strong>Find employees and fill missing details in order</strong></summary>

Active filters stay visible above the directory. Remove one to widen the list or choose **Clear all** to see all accessible records, including archived employees. After an edit, the directory follows the employee to their new position if they still match.

![Directory filtered by status, department, employment type and location](docs/screenshots/workforceph-hr/hr-chips.png)

In **Employees → Tools → Missing details**, choose a category and select **Review in order**. Use **Skip** when information is unavailable. **Save & Next** opens a comparison of the fields you changed.

![Missing details review with progress, Previous, Skip and Save & Next](docs/screenshots/workforceph-hr/hr-walk.png)

Check old and new values together. Return to editing or confirm to save and continue.

![Review of department, job title and reporting manager changes](docs/screenshots/workforceph-hr/hr-review.png)

</details>

<details>
<summary><strong>Directory views and attendance exceptions</strong></summary>

In **Employees**, open **Columns & views** to choose detail columns, change the sort order and save a filtered view on this PC. For example, keep one view for new hires at a particular location and another for your whole department.

![Employee directory with ordered columns and a named view](docs/screenshots/workforceph-hr/hr-views.png)

In **Attendance**, choose a date and select an exception count to narrow the roster. One employee can have several flags. Check the schedule and leave details before treating a missing punch as an absence.

![Daily attendance with exception counts and reasons beside each employee](docs/screenshots/workforceph-hr/hr-exceptions.png)

</details>

<details>
<summary><strong>Resume a draft or jump to another page</strong></summary>

Use **Save for later** to set aside a new interview, onboarding task or service request on a Windows PC. **Resume draft** moves the saved copy back into the form. **Keep this session** lasts until sign-out or exit. Save explicitly before leaving a form.

![Employee services with controls to resume or delete a saved draft](docs/screenshots/workforceph-hr/hr-recovery.png)

Press **F1** for the page shortcuts available in your workspace. Use **Ctrl+K** to search.

![Keyboard guide showing available pages and their shortcuts](docs/screenshots/workforceph-hr/hr-keyboard.png)

</details>

### Check coverage before approving leave

Open **Leave → Requests → Needs my review** to see which teammates have approved or pending leave on the same half-days. The review highlights the overlap with the fewest scheduled teammates free of leave. Missing shifts appear separately so you can confirm cover before deciding.

![Team coverage for a fictional leave request with separate approved and pending absences](docs/screenshots/workforceph-hr/hr-coverage.png)

### Workforce Payroll

A separate desktop keeps financial administration focused while retaining the same employee records and original payroll history. Preparation and independent approval remain distinct.

<details>
<summary><strong>Monthly register — preparation, review and exports</strong></summary>

![Workforce Payroll monthly register in the charcoal dark theme](docs/screenshots/workforce-beta1/payroll-monthly-dark.png)

</details>

<details>
<summary><strong>Display preferences — shared visual language, separate app</strong></summary>

![Workforce Payroll settings in the charcoal dark theme](docs/screenshots/workforce-beta1/payroll-settings-dark.png)

</details>

### Workforce Employee

The Android app connects directly to the company's backend. Staff accounts receive the same own-record view when using it.

<p align="center">
  <img src="docs/screenshots/workforce-beta1/employee-home.png" alt="Employee home with attendance and employment summary" width="240">
  <img src="docs/screenshots/workforce-beta1/employee-pay.png" alt="Employee's own approved payslips" width="240">
  <img src="docs/screenshots/workforce-beta1/employee-profile.png" alt="Employee profile and private profile-photo controls" width="240">
</p>

<p align="center"><sub>Home and attendance · Own payslips · Profile and contact details</sub></p>

<details>
<summary><strong>Android company sign-in</strong></summary>

<img src="docs/screenshots/workforce-beta1/employee-signin.png" alt="Workforce Employee company sign-in on Android" width="320">

</details>

## A consistent experience

- **Focused applications:** HR operations, payroll administration and employee self-service each have their own app.
- **Desktop navigation** adapts to the window. WorkforcePH HR uses an indigo sidebar with a lavender selection and switches to an icon rail in narrow windows.
- **Shared company records:** the three apps use the same company deployment, with permissions enforced for each workflow.

The current HR source is **1.0.0-beta.39**. See [employee activity and history](docs/EMPLOYMENT-HISTORY.md), [how team coverage works](docs/LEAVE-POLICIES.md) or [published releases](https://github.com/tatselkrik/workforceph/releases).

## Installation and updates

The public releases contain **source snapshots**. Each deployment uses its own Supabase project, matching migrations and functions, and packaged client configuration. Android also uses the company's Firebase configuration and signing identity. Start with the [deployment configuration guide](config-examples/README.md).

Company-configured Windows installers and signed Android APKs are distributed by the deployment operator. Save your work before installing an update, and use a package supplied for your company. See the [user guide](docs/USER-GUIDE.md) for setup and everyday workflows.

Users sign in to their company account without an in-app database chooser.

## How the suite fits together

```mermaid
flowchart LR
    HR["WorkforcePH HR<br/>Windows desktop"] --> Company[("Company Supabase<br/>Auth · protected data · files")]
    Payroll["Workforce Payroll<br/>Windows desktop"] --> Company
    Employee["Workforce Employee<br/>Android + own-record Rust service"] --> Company
    Alerts["Firebase Cloud Messaging<br/>Generic device alerts"] --> Employee
```

The desktop apps share Rust domain and financial code. Workforce Employee embeds its own-record Rust service inside the Android app.

## Developer setup

The repository keeps the established source layout and pinned lockfiles:

```text
workforceph/
├── src/                 WorkforcePH HR and shared Rust implementation
├── payroll-desktop/     Workforce Payroll executable
├── employee-android/    Android shell, lifecycle and Rust bridge
├── employee-portal/     Shared own-record service library for Android
├── supabase/            Versioned migrations and protected functions
├── tests/               Workflow, transport and release checks
├── tools/               Build, packaging and verification utilities
└── docs/                User guides, feature references and screenshots
```

On a configured Windows development workstation with Rust/MSVC:

```powershell
cargo test --workspace --locked
cargo build --workspace --release --locked
```

The outputs retain the compatible names `hris-desktop.exe` and `payroll-desktop.exe`. See the [Android guide](employee-android/README.md) for its pinned SDK/JDK/Gradle toolchain and private packaging workflow. Deployment profiles, Firebase configuration and signing keys must be supplied privately; they are excluded from Git.

The workflow checks public source, employee-service behaviour, native builds and database contracts on standard public GitHub-hosted runners. It does not upload configured packages, use deployment secrets or apply hosted migrations. Local company packaging is separate from CI.

## Records and access

- **Private by design:** credentials, signing keys, company records, deployment profiles, database dumps and build caches are excluded from source. Client packages contain publishable configuration; server keys must never enter an app.
- **Recorded transactions:** payroll payment and remittance records do not transfer money or file government returns. Agency file preparation is distinct from official validator acceptance.
- **Biometric devices:** the device connection control is visible and disabled.

## Documentation

| Documentation | Reference |
| --- | --- |
| All guides and feature references | [Documentation index](docs/README.md) |
| Everyday workflows across the three apps | [User guide · Markdown](docs/USER-GUIDE.md) · [Download Word guide](docs/Workforce-Suite-User-Guide.docx) |
| Releases, tags and compatibility | [Versioning and packaging](docs/WORKFORCE-RELEASES.md) |
| Company packaging inputs | [Deployment configuration](config-examples/README.md) |
| Payroll architecture | [Separate Payroll Desktop](docs/PAYROLL-DESKTOP.md) |
| Android build and operation | [Employee app guide](employee-android/README.md) |
| Android notifications | [Protected push pipeline](docs/ANDROID-PUSH.md) |
| Screenshot provenance | [Reviewed gallery](docs/screenshots/workforce-beta1/README.md) |

<p align="center"><sub>WorkforcePH · Public source, company-specific deployments · Built with Rust</sub></p>
