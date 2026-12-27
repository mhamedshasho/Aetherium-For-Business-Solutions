import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const html = read("../index.html");

const styles = read("../styles.css");

const sql = read("../supabase/schema.sql");
const invite = read("../supabase/functions/invite-worker/index.ts");
const buildWorkflow = read("../.github/workflows/build-portable-windows.yml");
const config = read("../desktop/src-tauri/tauri.conf.json");
const rustMain = read("../desktop/src-tauri/src/main.rs");
const rustEngine = read("../desktop/src-tauri/src/invoice_engine.rs");
const rustLicense = read("../desktop/src-tauri/src/license_engine.rs");

const required = (condition, message) => assert.ok(condition, message);

const ownerConsole = read("../tools/owner-console/index.html");
const ownerConsoleReadme = read("../tools/owner-console/README.md");
const issuerSource = read("../tools/license-issuer/src/main.rs");
const issuerCargo = read("../tools/license-issuer/Cargo.toml");
required(ownerConsole.includes('id="requestFile"') && ownerConsole.includes('id="paymentVerified"'), "Local owner console must import activation requests and require a manual payment attestation.");
required(ownerConsole.includes("data.product_id!==PRODUCT") && ownerConsole.includes("hex64(data.device_fingerprint)"), "Local owner console must validate product and device fingerprint structure.");
required(ownerConsole.includes('id="keyPath"') && ownerConsole.includes('quotePS(keyPath)') && !ownerConsole.includes("secure-owner-usb"), "Local owner console must require an explicit private-key path and must not hardcode an owner secret path.");
required(ownerConsole.includes("LOCAL / OFFLINE MODE") && ownerConsole.includes("لا يوجد اتصال بخادم الترخيص"), "Local owner console must clearly disclose its offline-only status.");
required(ownerConsole.includes("scope:\"local-session-only\"") && ownerConsole.includes("لا يعتبر سجلاً مركزياً"), "Local audit entries must be explicitly scoped to the browser session.");
required(ownerConsole.includes("cargo run --release --manifest-path tools/license-issuer/Cargo.toml -- issue") && ownerConsole.includes("downloadRequest"), "Local owner console must prepare an issuer command and normalized activation request without signing in the browser.");
required(ownerConsoleReadme.includes("not the hosted Platform Owner Dashboard") && ownerConsoleReadme.includes("Never paste the private key itself"), "Owner console documentation must disclose scope and protect the private signing key.");
const ownerScripts = [...ownerConsole.matchAll(/<script>([\\s\\S]*?)<\\/script>/gi)].map(match => match[1]);
required(ownerScripts.length === 1, "Local owner console must have one self-contained application script.");
for (const [index, source] of ownerScripts.entries()) {
  try { new Function(source); } catch (error) {
    throw new Error(`Local owner console JavaScript block ${index + 1} has a syntax error: ${error.message}`);
  }
}
required(issuerCargo.includes('features = ["zeroize"]'), "Ed25519 signing keys must enable zeroize support.");
required(issuerSource.includes("drop(signing_key)") && issuerSource.includes("write_new_certificate") && issuerSource.includes("create_new(true)"), "Issuer must drop signing keys and prevent overwriting public keys or issued certificates.");
required(issuerSource.includes("certificate_output_never_overwrites_an_existing_file") && issuerSource.includes("public_key_output_never_overwrites_an_existing_file"), "Issuer output overwrite regression tests are required.");


required(html.includes('<link rel="stylesheet" href="./styles.css" />') && !/<style\b/i.test(html), "Application styles must be maintained in the external stylesheet.");
required(buildWorkflow.includes("Copy-Item styles.css desktop/dist/styles.css -Force") && buildWorkflow.includes('"styles.css"'), "The portable Windows build must bundle the external stylesheet.");
required(styles.includes('html[dir="rtl"]') && styles.includes('html[dir="ltr"]'), "External styles must support both RTL and LTR layouts.");
required(html.includes("translateAttributes(element, language)") && html.includes("document.documentElement.dir = rtl ? 'rtl' : 'ltr'"), "Language switching must update page direction and localized attributes.");
required(html.includes("document.body.dir = rtl ? 'rtl' : 'ltr'") && html.includes("translateTree(root, language)"), "Language direction and dynamic translations must apply to the full interface.");
required(["ar","en","tr","fr","es","de"].every(language => html.includes(language)), "All six supported interface languages must remain available.");
required(html.includes("ملخص مساحة العمل — ستظهر المؤشرات بعد تسجيل بياناتك على الخادم") && html.includes("Workspace summary — metrics will appear"), "Long dashboard descriptions must have localized equivalents.");
required(html.includes("'وضع المعاينة':['Preview mode'") && html.includes("'غير مسجل':['Signed out'"), "Preview and signed-out states must be localized.");
required(html.includes("'اسم Aetherium ثابت؛ يمكنك تخصيص مساحة العمل والشعار وبيانات حسابك'") && html.includes("'التحديث المباشر غير متاح: لم يتم ربط الخادم بعد.'"), "Workspace identity and dynamic server messages must be localized.");
required(html.includes("const invoicePrefix = 'تم حفظ الفاتورة في حساب '") && html.includes("invoiceSaved[localeIndex].replace('{name}', customerName)"), "Invoice success messages must localize while preserving customer-entered names.");
required(html.includes("'الحفظ متوقف مؤقتاً: لم يتم ربط خادم آمن وتسجيل الدخول بعد. لم تُحفظ أي تغييرات.'") && html.includes("'الطلبات متتابعة لتخفيف الضغط على الخادم…'"), "Server safety and request-queue messages must be localized.");
required(html.includes("'جاري التحديث':['Refreshing…'") && html.includes("'حجم الصورة يجب ألا يتجاوز 1 ميغابايت'"), "Loading and image validation messages must be localized.");

required(html.includes('id="license-panel"') && html.includes('id="create-activation-request"') && html.includes('id="license-certificate-file"'), "Settings must expose the offline license activation panel.");
required(html.includes("licenseActivation.init();") && html.includes("get_license_status") && html.includes("create_activation_request") && html.includes("install_license_certificate"), "The license UI must call the native activation and status commands.");
required(html.includes("if (!licenseActivation?.status?.is_perpetual)") && html.includes("يلزم تفعيل رخصة Aetherium صالحة"), "Business actions must fail closed until a valid lifetime license is verified.");
required(html.includes("file.size > 65536") && html.includes("this.render(verified)"), "License import must enforce the certificate size limit and render only native verification results.");
required(rustMain.includes("create_activation_request") && rustMain.includes("install_license_certificate") && rustMain.includes("get_license_status"), "Native license activation commands must be registered.");
required(rustLicense.includes("VerifyingKey") && rustLicense.includes("verify(&canonical_payload, &signature)") && rustLicense.includes("payload.device_fingerprint != expected_device_fingerprint"), "Native license verification must check Ed25519 signature and device binding.");
required(rustLicense.includes("replaces_an_existing_stored_certificate"), "License storage replacement regression test is required.");

required(html.includes("appPreferences.init();") && html.includes("aetherium-preferences-v1"), "Device-local application preferences must initialize and persist.");
required(html.includes('id="setting-ui-density"') && html.includes('id="setting-font-scale"'), "Settings must expose density and font-scale controls.");
required(html.includes('id="setting-reduced-motion"') && html.includes('id="setting-confirm-actions"'), "Settings must expose reduced-motion and sensitive-action confirmation preferences.");
required(html.includes("These settings affect presentation only") || html.includes("These settings affect presentation only"), "Preferences must not be treated as authorization.");
required(styles.includes('html[data-ui-density="compact"]') && styles.includes('html[data-ui-font-scale="large"]'), "Settings CSS must implement density and font-size preferences.");
required(styles.includes('html[data-reduce-motion="true"]'), "The custom reduced-motion preference must disable UI animation.");
required(html.includes("'تفضيلات الاستخدام':['Usage Preferences'") && html.includes("'تقليل الحركة':['Reduce Motion'"), "New settings labels must be localized.");

required(html.includes("showBackendUnavailableBanner();"), "The app must show the backend-unavailable warning.");
required(html.includes('class="skip-link" href="#main-content"') && html.includes('id="main-content" tabindex="-1"'), "Keyboard users must have a skip link to the main content.");
required(styles.includes(".skip-link:focus-visible") && styles.includes(":focus-visible"), "Skip navigation and keyboard focus must remain visible.");
required(html.includes('name="twitter:title"') && html.includes('name="twitter:description"') && html.includes('name="twitter:image"'), "Social preview metadata must include title, description, and image.");
required(html.includes("النسخة الحالية في وضع المعاينة") && !html.includes("تصدير/استيراد في مكان واحد"), "Public metadata must not claim unavailable preview-mode features.");
required(html.includes("function requireServerConnection()"), "The fail-closed write guard is missing.");
required(!html.includes('id="export-btn"') && !html.includes('id="import-btn"'), "Unbacked data transfer controls must remain hidden.");
required(html.includes("const dataIO = {") && html.includes("Data transfer controls stay unavailable"), "Disabled data transfer controls must not cause null-element startup errors.");
required(!html.includes("أليكس مورغان") && !html.includes("سارة تشين") && !html.includes("12 عضواً"), "Dashboard must not display fabricated team identities or counts.");
required(!html.includes("Live · Updated 2 minutes ago") && !html.includes("تم التحديث قبل"), "Dashboard must not claim fabricated live refresh times.");
required(html.includes("function lockPreviewBusinessControls()") && html.includes("lockPreviewBusinessControls();"), "Preview mode must lock server-dependent controls.");
required(html.includes("'#view-invoice input'") && html.includes("'#view-invoice button'"), "Invoice entry and print actions must remain locked before server setup.");
for (const view of ["sales", "finance", "ops", "reports", "alerts", "customers"]) {
  required(html.includes(`#view-${view} button:not(.filter-pill):not([data-jump]):not([data-view])`), `${view} actions must remain locked in preview mode.`);
}

required(!html.includes('<div id="team-editor"') && !html.includes("aetherium-team"), "Local team administration must not be exposed or persisted.");
required(!html.includes("localStorage.getItem('aetherium-customers')"), "Preview mode must not load business records from local storage.");
required(html.includes("Business records are never loaded from local storage in preview mode."), "Preview customer state must remain empty until server data is available.");

required(html.includes("تظهر إدارة الأعضاء والأدوار والصلاحيات للمالك"), "Team administration must be reserved for an authenticated owner/admin.");

const inlineScripts = [...html.matchAll(/<script(?:\s[^>]*)?>([\s\S]*?)<\/script>/gi)].filter(match => !match[0].slice(0, match[0].indexOf(">")).includes("src=")).map(match => match[1]).filter(source => source.trim());
for (const [index, source] of inlineScripts.entries()) {
  try { new Function(source); } catch (error) {
    throw new Error(`Inline JavaScript block ${index + 1} has a syntax error: ${error.message}`);
  }
}

required(/save\(\)\s*\{\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Invoice save must fail closed.");
required(/deleteCustomer\(id\)\s*\{\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Customer deletion must fail closed.");
required(/handleFile\(file\)\s*\{\s*if \(!file\) return;\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Data import must fail closed.");
required(!html.includes("Business records will be persisted through the connected Supabase workspace."), "A no-op persistence implementation must not claim server persistence.");

for (const table of ["customers", "invoices", "business_records"]) {
  const marker = `on public.${table} for insert to authenticated`;
  const start = sql.indexOf(marker);
  const end = start < 0 ? -1 : sql.indexOf("\n);", start);
  const policyBlock = start < 0 || end < 0 ? "" : sql.slice(start, end);
  required(policyBlock.includes("created_by = (select auth.uid())"), `${table} inserts must bind creator identity to auth.uid().`);
}
required(sql.includes("aetherium_guard_membership_update_before"), "Membership role-protection trigger is missing.");
required(sql.includes("aetherium_guard_organization_owner_before"), "Organization owner-protection trigger is missing.");
required(sql.includes("aetherium_guard_customer_identity"), "Customer creator/tenant identity trigger is missing.");
required(sql.includes("aetherium_guard_invoice_identity"), "Invoice creator/tenant identity trigger is missing.");
required(sql.includes("aetherium_guard_business_record_identity"), "Business record creator/tenant identity trigger is missing.");
required(sql.includes("new.role = 'owner' and old.role <> 'owner'"), "The workspace owner must be able to update non-role profile fields.");
function sqlFunctionBlock(signature, delimiter) {
  const start = sql.indexOf(signature);
  if (start < 0) return "";
  const end = sql.indexOf(delimiter, start);
  return end < 0 ? "" : sql.slice(start, end + delimiter.length);
}
const membershipGuard = sqlFunctionBlock("create or replace function public.aetherium_guard_membership_update()", "$guard$;");
const organizationGuard = sqlFunctionBlock("create or replace function public.aetherium_guard_organization_owner()", "$guard$;");
const recordGuard = sqlFunctionBlock("create or replace function public.aetherium_guard_business_record_identity()", "$guard$;");
const invitationAcceptance = sqlFunctionBlock("create or replace function public.accept_aetherium_invitation(p_token text)", "$;");
required(membershipGuard.includes("security invoker"), "Membership trigger must run with invoker privileges.");
required(organizationGuard.includes("security invoker"), "Organization trigger must run with invoker privileges.");
required(recordGuard.includes("security invoker"), "Record identity trigger must run with invoker privileges.");
required(invitationAcceptance.includes("security definer") && invitationAcceptance.includes("set search_path = ''"), "Invitation acceptance must use a definer function with an empty search_path.");
required(sql.includes("revoke all on function public.aetherium_has_permission(uuid, text) from public, anon;"), "Permission helper must not be executable by anon or PUBLIC.");
required(sql.includes("grant execute on function public.aetherium_has_permission(uuid, text) to authenticated;"), "Authenticated RLS policies need permission-helper execution.");
const permissionHelper = sqlFunctionBlock("create or replace function public.aetherium_has_permission(", "$function$;");
const ownerCreationTrigger = sqlFunctionBlock("create or replace function public.aetherium_add_workspace_owner()", "$function$;");
const rateLimitFunction = sqlFunctionBlock("create or replace function public.aetherium_consume_rate_limit(", "$rate$;");
required(permissionHelper.includes("security definer") && permissionHelper.includes("set search_path = ''"), "RLS permission helper must use a locked search_path.");
required(ownerCreationTrigger.includes("security definer") && ownerCreationTrigger.includes("set search_path = ''") && ownerCreationTrigger.includes("auth.uid()) is null"), "Workspace owner trigger must require an authenticated creator.");
required(sql.includes("revoke all on function public.aetherium_add_workspace_owner() from public, anon, authenticated;"), "Workspace owner trigger must not be directly callable by clients.");
required(rateLimitFunction.includes("security definer") && rateLimitFunction.includes("set search_path = ''"), "Rate-limit function must use a locked search_path.");
required(sql.includes("revoke all on function public.aetherium_consume_rate_limit(text, integer, integer) from public, anon, authenticated;"), "Rate-limit function must not be callable by browser roles.");

required(sql.includes("revoke all on function public.accept_aetherium_invitation(text) from public, anon;"), "Invitation acceptance must not be executable by anon or PUBLIC.");
required(sql.includes("grant execute on function public.accept_aetherium_invitation(text) to authenticated;"), "Signed-in workers must be able to accept invitations.");
required(!sql.includes("raw_user_meta_data"), "Authorization must not trust user-editable metadata.");

required(!invite.includes('Access-Control-Allow-Origin": "*"'), "Invitation endpoint must not use wildcard CORS.");
required(invite.includes("AETHERIUM_ALLOWED_ORIGINS"), "Invitation endpoint origin allowlist is missing.");
required(invite.includes("aetherium_consume_rate_limit"), "Server-side invitation rate limiting is missing.");
required(sql.includes("aetherium_rate_limits"), "Private rate-limit storage is missing.");
required(sql.includes("foreign key (organization_id, customer_id)"), "Invoices must not reference customers from another organization.");
required(invite.includes('configuredAppUrl.protocol !== "https:"'), "Invitation destination must use HTTPS.");
required(invite.includes("allowedOrigins.includes(configuredAppUrl.origin)"), "Invitation destination must match an allowed origin.");
required(!invite.includes("insertError.message") && !invite.includes("error.message"), "Invitation endpoint must not expose internal error details.");

required(config.includes("frame-ancestors 'none'"), "Desktop WebView CSP must block framing.");
required(config.includes('"withGlobalTauri": true'), "Tauri native invoke bridge must be enabled.");
required(rustMain.includes("calculate_invoice_totals") && rustMain.includes("generate_handler!"), "Rust invoice command must be registered.");
required(rustEngine.includes("checked_mul") && rustEngine.includes("checked_add"), "Rust invoice calculations must use checked arithmetic.");
required(rustEngine.includes("MAX_ITEMS") && rustEngine.includes("discount_bps > 10_000"), "Rust invoice engine must enforce input limits.");
required(rustEngine.includes("#[cfg(test)]") && rustEngine.includes("calculates_subtotal_discount_tax_and_total_in_minor_units"), "Rust invoice engine unit tests are required.");

required(html.includes('id="desktop-sidebar-toggle"') && html.includes("desktopShell.init();"), "Desktop sidebar collapse control must initialize.");
required(html.includes("desktop-command-center") && html.includes('data-jump="invoice"') && html.includes('data-jump="customers"'), "Overview must expose real quick navigation actions.");
required(html.includes("بيانات مباشرة") && html.includes("غير متاحة"), "Desktop command center must disclose unavailable live data instead of inventing metrics.");
required(styles.includes("body.sidebar-collapsed .app-shell") && styles.includes(".desktop-command-center"), "Desktop workspace layout styles must be present.");
required(html.includes("'مركز إدارة العمل':['Workspace Command Center'") && html.includes("'حالة مساحة العمل':['Workspace Status'"), "Desktop command center labels must be localized.");

console.log("Aetherium security smoke checks: PASS");
console.log("Verified: fail-closed UI, creator-bound inserts, immutable record identity, protected roles/ownership, strict invitation CORS, desktop CSP.");
