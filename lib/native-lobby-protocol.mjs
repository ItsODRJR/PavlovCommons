// Public clients may request only measured game-client operations, never worker routes.
import {nativeDraft} from './native-session-pilot.mjs';
export const lobbyBuilds = ['update22', 'update28'];
export const lobbyId = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
export const steamIdentity = /^7656119\d{10}$/;
export const lobbySecret = /^[a-f0-9]{64}$/;
export const lobbyError = (status, message) => { throw Object.assign(Error(message), {status}); };
export function nativeClientRequest(build, method, path, body, steamId) {
  if (!lobbyBuilds.includes(build) || !steamIdentity.test(steamId || '')) lobbyError(403, 'Lobby identity rejected');
  if (typeof path !== 'string' || path.length > 2048 || /[%?#\\\s]/.test(path)) lobbyError(400, 'Invalid native client path');
  if (!body || typeof body !== 'object' || Array.isArray(body)) lobbyError(400, 'JSON object required');
  let action, id, draft;
  if (build === 'update28') {
    const match = /^\/sessions\/v1\/(create|status|join|cancel)$/.exec(path);
    if (method !== 'POST' || !match) lobbyError(404, 'Unsupported native client route');
    action = match[1];
    if (action === 'create') draft = nativeDraft(body);
    else { if (Object.keys(body).some(k => k !== 'id')) lobbyError(400, 'Unexpected native client field'); id = body.id; }
  } else {
    const p = path.split('/');
    if (method === 'POST' && p.length === 7 && p.slice(0,4).join('/') === '/v2/server/find') {
      let [map, mode, region] = p.slice(4);
      if (/^[A-Z][A-Z0-9_]*$/.test(map) && !/^[A-Z][A-Z0-9_]*$/.test(mode)) [map,mode] = [mode,map];
      action = 'create'; draft = nativeDraft({map, mode, region, settings:body});
    } else if (method === 'GET' && Object.keys(body).length === 0) {
      let match;
      if ((match = /^\/v1\/server\/find\/(status|cancel)\/([^/]+)$/.exec(path))) { action=match[1]; id=match[2]; }
      else if ((match = /^\/v1\/server\/join\/([^/]+)\/(\d+)$/.exec(path))) {
        if (match[2] !== steamId) lobbyError(403, 'Native player identity does not match Steam sign-in');
        action='join'; id=match[1];
      } else if ((match = /^\/v1\/server\/get\/full\/([^/]+)$/.exec(path))) { action='full'; id=match[1]; }
    }
    if (!action) lobbyError(404, 'Unsupported native client route');
  }
  if (action !== 'create' && !lobbyId.test(id || '')) lobbyError(400, 'Invalid lobby identifier');
  if (draft && draft.region !== 'America') lobbyError(409, 'This community hosts America only');
  return {action,id,draft};
}
