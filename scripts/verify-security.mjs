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

const required = (condition, message) => assert.ok(condition, message);

required(html.includes('<link rel="stylesheet" href="./styles.css" />') && !/<style\b/i.test(html), "Application styles must be maintained in the external stylesheet.");
required(buildWorkflow.includes("Copy-Item styles.css desktop/dist/styles.css -Force") && buildWorkflow.includes('"styles.css"'), "The portable Windows build must bundle the external stylesheet.");
required(styles.includes("[hidden] { display: none !important; }"), "Hidden account and owner controls must remain visually hidden despite component styles.");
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
required(html.includes('id="server-project-url"') && html.includes('id="server-publishable-key"'), "Guided setup must collect only the project URL and public API key.");
required(html.includes("this.validUrl(url)") && html.includes("u.hostname.endsWith('.supabase.co')") && html.includes("u.protocol === 'https:'"), "Guided setup must restrict URLs to HTTPS Supabase project hosts.");
required(html.includes("validPublicKey(key)") && html.includes("payload.role==='anon'") && html.includes("key.startsWith('sb_publishable_')"), "Browser setup must accept public keys only and reject legacy service-role JWTs.");
required(html.includes("aetherium-server-config") && html.includes("localStorage.setItem(this.storageKey"), "Server setup may persist the public connection configuration locally.");
required(html.includes("Business actions remain locked") && html.includes("This does not mean authentication"), "A successful endpoint test must not claim business data or authentication readiness.");
required(html.includes("serverSetup.init();"), "Guided setup controller must be initialized.");
required(html.includes("accountAccess.init();") && html.includes("auth.signUp({email,password})") && html.includes("auth.signInWithPassword({email,password})"), "Account sign-up and sign-in must use Supabase Auth.");
required(html.includes('id="worker-invitation-input"') && html.includes("accept_aetherium_invitation") && html.includes("p_token:token"), "Workers must be able to paste and accept an invitation link or token.");
required(html.includes("functions.invoke('invite-worker'") && html.includes("['owner','admin'].includes(this.membership.role)"), "Only an owner or admin can create worker invitations.");
required(html.includes("navigator.onLine") && html.includes("addEventListener('offline'") && html.includes("No changes were sent"), "Offline use must be visibly blocked without queued writes.");
required(html.includes("supabase.com") && html.includes("زائر بلا وصول"), "Onboarding must distinguish owner setup and permissionless worker entry.");
required(html.includes("auth/v1/health") && html.includes("setInterval(()=>this.probeServer(),60000)"), "Supabase reachability must be monitored and reported while online.");
required(html.includes("previous.auth.signOut()") && html.includes("authSubscription?.unsubscribe()") && html.includes("configGeneration"), "Switching or clearing server settings must discard the old auth session and event listener.");
required(html.includes("واجهة مصادقة Supabase تستجيب") && html.includes("لم يتم التحقق من مخطط قاعدة البيانات"), "Health messaging must not imply that schema or RLS are verified.");
required(html.includes("loadTeamMembers()") && html.includes("saveTeamMember(userId)") && html.includes("from('organization_members').update({role,permissions})"), "Owner/admin role and permission changes must be saved to the protected server membership table.");
required(html.includes("member.role==='owner'") && html.includes("protectedOwner||self?'disabled':''"), "The UI must protect owner membership and prevent editing oneself through the team editor.");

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

console.log("Aetherium security smoke checks: PASS");
console.log("Verified: fail-closed UI, creator-bound inserts, immutable record identity, protected roles/ownership, strict invitation CORS, desktop CSP.");
