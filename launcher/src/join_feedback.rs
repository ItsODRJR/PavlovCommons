//! Explain observed join failures without inventing a kick, ban, or blocked port.
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Reason {
    pub code: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub action: &'static str,
    pub needles: &'static [&'static str],
}
pub static UNKNOWN: Reason = Reason {
    code: "reason_not_reported",
    title: "Could not join",
    detail: "The game or server did not report a specific reason.",
    action: "Return to the server list, refresh it and try again.",
    needles: &[],
};
pub static REASONS: &[Reason] = &[
    Reason {
        code: "actor_initialization_failed",
        title: "Game objects could not initialize",
        detail: "The client reported that it could not initialize objects sent by the server. The exact object and underlying cause were not reported here.",
        action: "Verify the installed Workshop package on the joining PC and check its client log.",
        needles: &[
            "actorchannelfailure",
            "serializenewactorfailedtofindspawnactor",
            "serializenewactorstaticactorfailedtoload",
        ],
    },
    Reason {
        code: "password_rejected",
        title: "Incorrect server password",
        detail: "The server rejected the password.",
        action: "Check the password with the host and join again.",
        needles: &[
            "invalidpassword",
            "incorrectpassword",
            "wrongpassword",
            "badpassword",
        ],
    },
    Reason {
        code: "server_full",
        title: "Server is full",
        detail: "The server has no free player slots.",
        action: "Refresh the server list and join when a slot opens.",
        needles: &[
            "serverfull",
            "serverisfull",
            "toomanyplayers",
            "atplayercapacity",
        ],
    },
    Reason {
        code: "server_ban",
        title: "Server access denied",
        detail: "The server reported that this account is banned.",
        action: "Contact the server administrator if you believe this is a mistake.",
        needles: &[
            "youarebanned",
            "bannedfromthisserver",
            "bannedfromtheserver",
            "bannedfromserver",
            "=banned",
        ],
    },
    Reason {
        code: "game_build_mismatch",
        title: "Different game versions",
        detail: "The client and server game builds do not match.",
        action: "Launch the same update as the server (U22 or U28).",
        needles: &[
            "outdatedclient",
            "outdatedserver",
            "incompatiblenetworkversion",
            "networkversionmismatch",
            "differentgamebuild",
            "gameversionmismatch",
        ],
    },
    Reason {
        code: "map_revision_mismatch",
        title: "Map version does not match",
        detail: "The selected map files do not match the version required by the server.",
        action: "Select the server's exact Workshop upload in Commons, then retry.",
        needles: &[
            "packagemismatch",
            "packagemismatched",
            "mapversionmismatch",
            "workshoprevisionmismatch",
            "doesnotmatchtherequestedsteamrevision",
            "cachedfilesdonotmatch",
            "contenthashmismatch",
            "mapfilesdonotmatch",
        ],
    },
    Reason {
        code: "map_missing",
        title: "Required map is missing",
        detail: "The game could not find a required map package.",
        action: "Install the required Workshop map for this build and retry.",
        needles: &[
            "missinglevelpackage",
            "packagemissing",
            "failedtofindpackage",
            "failedtoloadpackage",
            "couldnotfindmap",
            "mapisnotinstalled",
        ],
    },
    Reason {
        code: "steam_approval",
        title: "Steam sign-in required",
        detail: "Steam sign-in or account authorization is missing or expired.",
        action: "Sign in with Steam in Commons, then cancel and try again.",
        needles: &[
            "signinwithsteam",
            "http401",
            "invalidauthticket",
            "invalidticket",
            "steamvalidationrejected",
            "steamauthenticationfailed",
            "notloggedontosteam",
            "authsessionticket",
        ],
    },
    Reason {
        code: "server_crash",
        title: "Game server crashed",
        detail: "The server reported a game-process crash while preparing the match.",
        action: "Cancel and try a compatible map version or mode.",
        needles: &["workercrashed", "workercrash", "gameservercrashed"],
    },
    Reason {
        code: "map_unavailable",
        title: "Map could not be prepared",
        detail: "Steam or the game could not provide a usable copy of this map.",
        action: "Check the selected Workshop upload and its compatibility with this game build.",
        needles: &[
            "contentunavailable",
            "selectedmapcouldnot",
            "mapsetupfailed",
            "mapdownloadfailed",
            "unabletodownloadmanifest",
            "unavailablemaprevision",
        ],
    },
    Reason {
        code: "client_map_timeout",
        title: "Map download on the PC timed out",
        detail: "Steam took too long to prepare the required map on the PC.",
        action: "Check Steam's download queue, then cancel and retry.",
        needles: &["steamtooktoolongtopreparethemap", "clientcontenttimeout"],
    },
    Reason {
        code: "server_unresponsive",
        title: "Game server stopped responding",
        detail: "The game worker stopped reporting to the community.",
        action: "Refresh the server list or create a new lobby.",
        needles: &["gameworkerstoppedreporting", "workertimeout"],
    },
    Reason {
        code: "server_start_failed",
        title: "Game server could not start",
        detail: "The server could not finish loading the selected map and mode.",
        action: "Cancel and try a compatible map version or mode.",
        needles: &[
            "serverendedstartup",
            "startuptimeout",
            "startupfailed",
            "mapormodestartuptimedout",
        ],
    },
    Reason {
        code: "lobby_closed",
        title: "Lobby is no longer available",
        detail: "The temporary lobby ended or its reservation expired.",
        action: "Refresh the server list or create a new lobby.",
        needles: &[
            "lobbyhasended",
            "temporarylobbyclosed",
            "allocationreacheditstimelimit",
            "allocationexpired",
            "lobbyrequestwascancelled",
            "lobbyended",
            "invalidjoinkey",
            "joinkeyexpired",
        ],
    },
    Reason {
        code: "host_closed_connection",
        title: "Server closed the connection",
        detail: "The host ended or rejected this connection; no further reason was supplied.",
        action: "Refresh the server list and contact the host if it happens again.",
        needles: &[
            "hostclosedtheconnection",
            "serverclosedtheconnection",
            "connectionclosedbyhost",
        ],
    },
    Reason {
        code: "requests_throttled",
        title: "Too many requests",
        detail: "The community is temporarily limiting lobby requests.",
        action: "Wait a moment, then cancel and try again.",
        needles: &["toomanylobbyrequests", "ratelimit"],
    },
    Reason {
        code: "previous_lobby_pending",
        title: "Previous lobby is still preparing",
        detail: "Your earlier lobby request has not finished.",
        action: "Cancel that request before starting another.",
        needles: &["previouslobbyisstillpreparing"],
    },
    Reason {
        code: "no_capacity",
        title: "All game servers are busy",
        detail: "No worker became available for this lobby.",
        action: "Wait a moment, then cancel and try again.",
        needles: &[
            "noworkercollected",
            "allworkersoccupied",
            "allgameserversarebusy",
            "http429",
        ],
    },
    Reason {
        code: "service_unavailable",
        title: "Community service unavailable",
        detail: "Commons could not reach a ready lobby service.",
        action: "Check your connection and try again shortly.",
        needles: &[
            "httpslobbyserviceisunavailable",
            "http503",
            "serviceunavailable",
        ],
    },
    Reason {
        code: "connection_timeout",
        title: "Connection timed out",
        detail: "The connection did not receive a response in time.",
        action: "Check that the server is still running, then refresh and retry.",
        needles: &[
            "connectiontimeout",
            "connectiontimedout",
            "timedout",
            "timedoutwhileconnecting",
        ],
    },
];
fn normalized(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
pub fn reason(error: &str) -> &'static Reason {
    let text = normalized(error);
    REASONS
        .iter()
        .find(|r| {
            r.needles.iter().any(|needle| {
                needle
                    .strip_prefix('=')
                    .map_or_else(|| text.contains(needle), |exact| text == exact)
            })
        })
        .unwrap_or(&UNKNOWN)
}
pub fn message(error: &str) -> String {
    let r = reason(error);
    format!("{}. {} {}", r.title, r.detail, r.action)
}
pub fn vr_message(error: &str) -> String {
    let r = reason(error);
    if r.code == "reason_not_reported" {
        return "Could not join. No specific reason was reported. Cancel and try again.".into();
    }
    format!("{}. {}", r.title, r.action)
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Failure {
    pub id: String,
    pub at: i64,
    pub code: String,
    pub message: String,
    pub request_id: Option<String>,
}
pub fn record(error: &str) -> Failure {
    let request_id = error
        .split("(request ")
        .nth(1)
        .and_then(|v| v.split(')').next())
        .filter(|v| uuid::Uuid::parse_str(v).is_ok())
        .map(str::to_owned);
    Failure {
        id: uuid::Uuid::new_v4().to_string(),
        at: chrono::Utc::now().timestamp_millis(),
        code: reason(error).code.into(),
        message: message(error),
        request_id,
    }
}

/// Injected into the user's original U28 message-box asset. Native wording and
/// buttons remain intact; only allowlisted explanations are added via textContent.
pub fn modal_script() -> String {
    format!(
        r#"<script data-commons-join-help="1">
(function(){{
 var rules={rules},unknown={unknown},previous=null;
 function norm(value){{return value.toLowerCase().replace(/[^a-z0-9]/g,'');}}
 setInterval(function(){{
  var original=document.querySelector('[data-bind-value="{{{{messageBox.Message}}}}"]');
  var help=document.getElementById('commons-join-help');
  if(!original || !help)return;
  var text=original.textContent||'';if(text===previous)return;previous=text;
  var key=norm(text),match=null;
  for(var i=0;i<rules.length && !match;i++)for(var j=0;j<rules[i].needles.length;j++){{
   var needle=rules[i].needles[j];
   if(needle.charAt(0)==='='?key===needle.slice(1):key.indexOf(needle)!==-1){{match=rules[i];break;}}
  }}
  if(!match && /failedtoconnect|connectionfailed|joinfailed|couldnotjoin|connectionerror|pendingconnectionfailure|networkfailure/.test(key))match=unknown;
  help.textContent=match?match.detail+' '+match.action:'';
  help.style.display=match?'block':'none';
 }},250);
}})();
</script>"#,
        rules = serde_json::to_string(REASONS).unwrap(),
        unknown = serde_json::to_string(&UNKNOWN).unwrap()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn specific_reasons_win_over_generic_transport_errors() {
        for (input, code) in [
            (
                "Server connection received: ActorChannelFailure",
                "actor_initialization_failed",
            ),
            ("InvalidPassword", "password_rejected"),
            ("ServerFull", "server_full"),
            ("You are banned from this server", "server_ban"),
            ("OutdatedClient", "game_build_mismatch"),
            ("PackageMismatch", "map_revision_mismatch"),
            ("MissingLevelPackage", "map_missing"),
            ("HTTP 410: the original game worker crashed", "server_crash"),
            ("HTTP 429: Too many lobby requests", "requests_throttled"),
            (
                "HTTP 429: Your previous lobby is still preparing",
                "previous_lobby_pending",
            ),
            (
                "HTTP 410: The temporary lobby closed because no players remained",
                "lobby_closed",
            ),
            ("ConnectionTimeout", "connection_timeout"),
        ] {
            assert_eq!(reason(input).code, code, "{input}");
        }
        assert_eq!(reason("Connection lost").code, "reason_not_reported");
        assert_eq!(
            reason("Unknown error, maybe firewall or ban").code,
            "reason_not_reported"
        );
    }
    #[test]
    fn persisted_failure_contains_only_static_explanation_and_a_valid_request_id() {
        let request = uuid::Uuid::new_v4().to_string();
        let failure = record(&format!(
            "HTTP 503 (request {request}): private-token=secret https://private.invalid 10.0.0.1"
        ));
        let text = serde_json::to_string(&failure).unwrap();
        assert_eq!(failure.request_id.as_deref(), Some(request.as_str()));
        for secret in ["private-token", "secret", "private.invalid", "10.0.0.1"] {
            assert!(!text.contains(secret));
        }
        assert!(record("request not-a-uuid").request_id.is_none());
        assert!(message("unknown").contains("did not report"));
    }
}
