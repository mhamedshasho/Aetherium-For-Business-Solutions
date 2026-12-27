// Supabase Edge Function: invite-worker
// Required function secrets: SUPABASE_URL, SUPABASE_PUBLISHABLE_KEY,
// SUPABASE_SECRET_KEY, AETHERIUM_APP_URL.
import { createClient } from "https://esm.sh/@supabase/supabase-js@2.89.0";

const allowedOrigins = (Deno.env.get("AETHERIUM_ALLOWED_ORIGINS") || "")
  .split(",")
  .map((origin) => origin.trim())
  .filter(Boolean);

function corsHeaders(origin: string | null) {
  const headers: Record<string, string> = {
    "Vary": "Origin",
    "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
    "Access-Control-Allow-Methods": "POST, OPTIONS",
  };
  if (origin && allowedOrigins.includes(origin)) {
    headers["Access-Control-Allow-Origin"] = origin;
  }
  return headers;
}

function json(body: unknown, status = 200, origin: string | null = null) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { ...corsHeaders(origin), "Content-Type": "application/json" },
  });
}

function randomToken() {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

async function sha256(value: string) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

Deno.serve(async (request) => {
  const origin = request.headers.get("Origin");
  const originAllowed = Boolean(origin && allowedOrigins.includes(origin));

  if (request.method === "OPTIONS") {
    if (!originAllowed) return new Response(null, { status: 403, headers: corsHeaders(null) });
    return new Response(null, { status: 204, headers: corsHeaders(origin) });
  }
  if (request.method !== "POST") return json({ error: "Method not allowed" }, 405, origin);
  if (!originAllowed) return json({ error: "Origin is not allowed" }, 403, origin);

  const supabaseUrl = Deno.env.get("SUPABASE_URL");
  const publishableKey = Deno.env.get("SUPABASE_PUBLISHABLE_KEY");
  const secretKey = Deno.env.get("SUPABASE_SECRET_KEY");
  const appUrl = Deno.env.get("AETHERIUM_APP_URL");
  const authorization = request.headers.get("Authorization");

  if (!supabaseUrl || !publishableKey || !secretKey || !appUrl || !authorization) {
    return json({ error: "Server configuration or authentication is missing" }, 500, origin);
  }

  let configuredAppUrl: URL;
  try {
    configuredAppUrl = new URL(appUrl);
  } catch {
    return json({ error: "Invitation destination is not configured correctly" }, 500, origin);
  }
  if (configuredAppUrl.protocol !== "https:" || !allowedOrigins.includes(configuredAppUrl.origin)) {
    return json({ error: "Invitation destination must use an allowed HTTPS origin" }, 500, origin);
  }

  try {
    const payload = await request.json();
    const organizationId = String(payload.organization_id || "");
    const email = String(payload.email || "").trim().toLowerCase();
    if (!organizationId || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      return json({ error: "A valid organization and email are required" }, 400, origin);
    }

    const userClient = createClient(supabaseUrl, publishableKey, {
      global: { headers: { Authorization: authorization } },
      auth: { persistSession: false, autoRefreshToken: false },
    });
    const { data: { user }, error: authError } = await userClient.auth.getUser();
    if (authError || !user) return json({ error: "A valid signed-in user is required" }, 401, origin);

    const { data: member, error: memberError } = await userClient
      .from("organization_members")
      .select("role,status")
      .eq("organization_id", organizationId)
      .eq("user_id", user.id)
      .maybeSingle();

    if (memberError || !member || member.status !== "active" || !["owner", "admin"].includes(member.role)) {
      return json({ error: "Only an active owner or admin can invite workers" }, 403, origin);
    }

    const token = randomToken();
    const tokenHash = await sha256(token);
    const adminClient = createClient(supabaseUrl, secretKey, {
      auth: { persistSession: false, autoRefreshToken: false },
    });

    const { data: rateAllowed, error: rateLimitError } = await adminClient.rpc(
      "aetherium_consume_rate_limit",
      {
        p_bucket_key: `invite:${user.id}`,
        p_limit: 5,
        p_window_seconds: 60,
      },
    );
    if (rateLimitError) return json({ error: "Invitation rate-limit check failed" }, 503, origin);
    if (!rateAllowed) return json({ error: "Too many invitations. Wait one minute and try again." }, 429, origin);

    const { error: insertError } = await adminClient.from("organization_invitations").insert({
      organization_id: organizationId,
      email,
      token_hash: tokenHash,
      invited_by: user.id,
      status: "pending",
      expires_at: new Date(Date.now() + 7 * 24 * 60 * 60 * 1000).toISOString(),
    });

    if (insertError) {
      console.error("Invitation insert failed", insertError.code || "database_error");
      return json({ error: "Invitation could not be created" }, 400, origin);
    }

    const link = new URL(appUrl);
    link.searchParams.set("invite", token);
    return json({ invitation_url: link.toString(), expires_in_days: 7, initial_role: "visitor" }, 201, origin);
  } catch (error) {
    console.error("Invitation request failed");
    return json({ error: "Invitation request failed" }, 500, origin);
  }
});
