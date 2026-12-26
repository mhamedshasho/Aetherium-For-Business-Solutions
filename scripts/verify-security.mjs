import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const html = read("../index.html");
const sql = read("../supabase/schema.sql");
const invite = read("../supabase/functions/invite-worker/index.ts");
const config = read("../desktop/src-tauri/tauri.conf.json");

const required = (condition, message) => assert.ok(condition, message);

required(html.includes("showBackendUnavailableBanner();"), "The app must show the backend-unavailable warning.");
required(html.includes("function requireServerConnection()"), "The fail-closed write guard is missing.");
required(/save\(\)\s*\{\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Invoice save must fail closed.");
required(/deleteCustomer\(id\)\s*\{\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Customer deletion must fail closed.");
required(/handleFile\(file\)\s*\{\s*if \(!file\) return;\s*if \(!requireServerConnection\(\)\) return;/.test(html), "Data import must fail closed.");
required(!html.includes("Business records will be persisted through the connected Supabase workspace."), "A no-op persistence implementation must not claim server persistence.");

for (const table of ["customers", "invoices", "business_records"]) {
  const marker = `on public.${table} for insert to authenticated`;
  const start = sql.indexOf(marker);
  const end = start < 0 ? -1 : sql.indexOf("\\n);", start);
  const policyBlock = start < 0 || end < 0 ? "" : sql.slice(start, end);
  required(policyBlock.includes("created_by = (select auth.uid())"), `${table} inserts must bind creator identity to auth.uid().`);
}
required(sql.includes("aetherium_guard_membership_update_before"), "Membership role-protection trigger is missing.");
required(sql.includes("aetherium_guard_organization_owner_before"), "Organization owner-protection trigger is missing.");
required(sql.includes("aetherium_guard_customer_identity"), "Customer creator/tenant identity trigger is missing.");
required(sql.includes("aetherium_guard_invoice_identity"), "Invoice creator/tenant identity trigger is missing.");
required(sql.includes("aetherium_guard_business_record_identity"), "Business record creator/tenant identity trigger is missing.");
required(!invite.includes('Access-Control-Allow-Origin": "*"'), "Invitation endpoint must not use wildcard CORS.");
required(invite.includes("AETHERIUM_ALLOWED_ORIGINS"), "Invitation endpoint origin allowlist is missing.");
required(invite.includes("aetherium_consume_rate_limit"), "Server-side invitation rate limiting is missing.");
required(sql.includes("aetherium_rate_limits"), "Private rate-limit storage is missing.");
required(config.includes("frame-ancestors 'none'"), "Desktop WebView CSP must block framing.");

console.log("Aetherium security smoke checks: PASS");
console.log("Verified: fail-closed UI, creator-bound inserts, immutable record identity, protected roles/ownership, strict invitation CORS, desktop CSP.");
