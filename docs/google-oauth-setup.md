# Google OAuth 2.0 setup (Google SSO)

**English** · [Português (Brasil)](pt-BR/google-oauth-setup.md)

Dissonance uses Google OAuth 2.0 authentication for secure sign-in with no need to manage passwords.

---

## 1. Create a Project in the Google Cloud Console

1. Go to the [Google Cloud Console](https://console.cloud.google.com/).
2. Create a new project or select an existing one (e.g. `dissonance-auth`).
3. In the side menu, go to **APIs & Services** > **OAuth consent screen**.

---

## 2. Configure the OAuth Consent Screen

1. Choose the user type:
   - **External** (recommended for groups of friends with personal/Gmail addresses) or **Internal** (Google Workspace).
2. Fill in the required fields:
   - **App name:** `Dissonance`
   - **User support email:** Your email
   - **Developer contact information:** Your email
3. **Scopes:**
   - Add the basic scopes: `.../auth/userinfo.email`, `.../auth/userinfo.profile`, `openid`.
4. **Test users:**
   - While the app is in testing mode, add the emails of the friends who will be allowed to sign in.

---

## 3. Create OAuth 2.0 Credentials

1. In the side menu, click **Credentials**.
2. Click **+ Create Credentials** > **OAuth client ID**.
3. **Application type:** `Web application`.
4. **Name:** `Dissonance Web Client`.
5. **Authorized JavaScript origins:**
   - `http://localhost:5173` (Frontend)
   - `http://localhost:4000` (Backend)
6. **Authorized redirect URIs:**
   - `http://localhost:4000/auth/google/callback` (Callback endpoint of the Phoenix backend)
7. Click **Create**.

---

## 4. Configure the `.env` File

Copy the generated **Client ID** and **Client Secret** and add them to the `.env` file at the project root:

```bash
GOOGLE_CLIENT_ID="your-client-id.apps.googleusercontent.com"
GOOGLE_CLIENT_SECRET="your-client-secret"
GOOGLE_REDIRECT_URI="http://localhost:4000/auth/google/callback"
FIRST_ADMIN_EMAIL="your-email@gmail.com"
```

---

## 5. How Access Works in Dissonance

1. The user clicks **Sign in with Google** in the frontend.
2. Google redirects to the Phoenix callback (`/auth/google/callback`).
3. The backend checks:
   - If the email matches `FIRST_ADMIN_EMAIL`, the user is automatically promoted to **Admin**.
   - If the email is on the **Allowlist** or the user is coming in through an **Invite Link**, the account is created/authorized with the **Member** role.
   - Otherwise, the sign-in is refused with the `access_denied` error.
