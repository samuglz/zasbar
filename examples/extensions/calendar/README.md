# Google Calendar

An example of an extension that signs in with OAuth. It reads your next events and opens their Meet
link. It asks only to read events.

## Set up

Google needs an app of your own:

1. In [Google Cloud Console](https://console.cloud.google.com), create a project and enable the
   **Google Calendar API**.
2. Under **Google Auth Platform**, fill in the consent screen (external) and publish the app. While
   it stays in testing, the session ends every 7 days.
3. Under **Clients**, create a client of type **Desktop app**.
4. In Zasbar, turn the extension on, open its settings and paste the client ID and secret under
   **Use my own app**.

Then run **Next events** and press Enter to sign in. Google warns that the app is not verified: it
is yours, so you can continue.
