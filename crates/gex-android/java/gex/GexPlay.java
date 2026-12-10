package gex;

import android.app.Activity;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import com.google.android.gms.games.GamesSignInClient;
import com.google.android.gms.games.PlayGames;
import com.google.android.gms.games.PlayGamesSdk;

/**
 * Google Play Games for a GEX game on Android (called from the player's native code, see
 * gex-android's play_games.rs). Every call returns at once: "" when it went off, or what's wrong.
 * Signing in happens by itself as the game starts (Play Games does it), once the game is set up
 * in the Play Console and the app has its project id.
 */
public final class GexPlay {
    private static Activity activity;
    private static volatile boolean signedIn;
    private static volatile String name = "";
    private static volatile String problem = "";

    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private GexPlay() {}

    /** A failure in words. Status 10 (DEVELOPER_ERROR) is the usual one while setting up. */
    private static String explain(Exception e) {
        if (e instanceof com.google.android.gms.common.api.ApiException
                && ((com.google.android.gms.common.api.ApiException) e).getStatusCode() == 10) {
            return "Google Play Games doesn't know this game yet: in the Play Console, the game's project ID, "
                + "its package name and the SHA-1 of the key it's signed with must match this export (" + e + ")";
        }
        return String.valueOf(e);
    }

    public static String start(final Activity a) {
        activity = a;
        // (What Java was handed, in the log: a wrong object here shows as calls going astray.)
        Log.i("GexPlay", "starting with " + a.getClass().getName());
        try {
            PlayGamesSdk.initialize(a.getApplicationContext());
        } catch (Throwable t) {
            return fail("starting", t);
        }
        MAIN.post(new Runnable() {
            public void run() {
                check(false);
            }
        });
        return "";
    }

    /** Whether the player is signed in (and their name); with `ask`, shows Play Games' sign-in. */
    private static void check(boolean ask) {
        try {
            GamesSignInClient c = PlayGames.getGamesSignInClient(activity);
            (ask ? c.signIn() : c.isAuthenticated()).addOnCompleteListener(task -> {
                signedIn = task.isSuccessful() && task.getResult().isAuthenticated();
                if (signedIn) {
                    problem = "";
                    PlayGames.getPlayersClient(activity).getCurrentPlayer().addOnSuccessListener(p -> name = p.getDisplayName());
                } else {
                    problem = task.isSuccessful() ? "not signed in to Google Play Games" : explain(task.getException());
                    Log.i("gex", "Play Games: " + problem);
                }
            });
        } catch (Throwable t) {
            fail("signing in", t);
        }
    }

    /** Play Games' own sign-in, for a game's "Sign in" button. */
    public static String signIn() {
        if (activity == null) {
            return "Play Games isn't started";
        }
        MAIN.post(() -> check(true));
        return "";
    }

    public static String unlock(String id) {
        if (!signedIn) {
            return problem.isEmpty() ? "not signed in to Google Play Games" : problem;
        }
        try {
            PlayGames.getAchievementsClient(activity).unlock(id);
            return "";
        } catch (Throwable t) {
            return fail("unlocking " + id, t);
        }
    }

    public static String submit(String board, long score) {
        if (!signedIn) {
            return problem.isEmpty() ? "not signed in to Google Play Games" : problem;
        }
        try {
            PlayGames.getLeaderboardsClient(activity).submitScore(board, score);
            return "";
        } catch (Throwable t) {
            return fail("posting to " + board, t);
        }
    }

    /** The signed-in player's name, or "". */
    public static String player() {
        return signedIn ? name : "";
    }

    private static String fail(String what, Throwable t) {
        problem = what + ": " + t;
        Log.w("gex", "Play Games, " + problem);
        return problem;
    }
}
