"""Steam metadata only. No Workshop file download or redistribution."""
import json
import re
from urllib.parse import urlparse, parse_qs, urlencode
from urllib.request import Request, build_opener, HTTPRedirectHandler
from urllib.error import HTTPError, URLError


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def item_id(value):
    value = value.strip()
    if re.fullmatch(r'[1-9][0-9]{0,19}', value):
        return value
    parsed = urlparse(value)
    if parsed.scheme == 'https' and parsed.hostname == 'steamcommunity.com' and parsed.path in ('/sharedfiles/filedetails/', '/sharedfiles/filedetails'):
        values = parse_qs(parsed.query).get('id', [])
        if len(values) == 1 and re.fullmatch(r'[1-9][0-9]{0,19}', values[0]):
            return values[0]
    raise ValueError('Use a positive Steam Workshop item ID or an https://steamcommunity.com/sharedfiles/filedetails/?id= URL')


def classify(requested, detail):
    result = {'id': requested, 'url': 'https://steamcommunity.com/sharedfiles/filedetails/?id=' + requested,
              'listed': True, 'availability': 'unknown', 'compatibility': 'unknown',
              'installedOnHost': 'unknown', 'installedOnPlayer': 'unknown', 'loadedInMatch': 'not-tested',
              'dependencies': None, 'availabilitySource': 'Steam GetPublishedFileDetails'}
    code = detail.get('result')
    if code == 9:
        result.update(availability='missing', reason='Steam reports file not found; removal and privacy cannot be distinguished from this response.')
    elif code == 15:
        result.update(availability='private', reason='Steam denied access. Private or restricted item; no access bypass is attempted.')
    elif code != 1:
        result['reason'] = 'Steam result ' + str(code) + '; item availability unknown.'
    elif str(detail.get('publishedfileid')) != requested:
        result['reason'] = 'Steam returned a different item identity.'
    elif str(detail.get('consumer_app_id')) != '555160':
        result.update(availability='incompatible', compatibility='wrong-game', reason='Steam consumer app is not Pavlov 555160.')
    elif detail.get('banned'):
        result.update(availability='unavailable', reason='Steam marks this item banned/unavailable.')
    elif detail.get('visibility') == 2:
        result.update(availability='private', reason='Steam marks the item private.')
    else:
        result.update(availability='available', reason='Public metadata is available for app 555160. This does not verify Update 28 compatibility, entitlement, download, or map load.')
    if isinstance(detail.get('title'), str): result['title'] = detail['title'][:120]
    if isinstance(detail.get('children'), list):
        result['dependencies'] = [str(c['publishedfileid']) for c in detail['children'] if isinstance(c, dict) and re.fullmatch(r'[1-9][0-9]{0,19}', str(c.get('publishedfileid', '')))]
    return result


def check_items(values):
    ids = [item_id(v) for v in values]
    if not ids or len(ids) > 50: raise ValueError('Check between one and fifty items')
    fields = {'itemcount': str(len(ids))}
    fields.update({'publishedfileids[' + str(i) + ']': v for i, v in enumerate(ids)})
    try:
        req = Request('https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/', data=urlencode(fields).encode())
        with build_opener(NoRedirect()).open(req, timeout=12) as response:
            raw = response.read(2000001)
        if len(raw) > 2000000: raise ValueError('Steam metadata response too large')
        details = json.loads(raw)['response']['publishedfiledetails']
        indexed = {str(d.get('publishedfileid')): d for d in details if isinstance(d, dict)}
        return [classify(v, indexed.get(v, {})) for v in ids]
    except (HTTPError, URLError, OSError, ValueError, KeyError, TypeError) as error:
        records = [classify(v, {}) for v in ids]
        for record in records: record['reason'] = 'Steam metadata check failed: ' + type(error).__name__ + '; availability remains unknown.'
        return records
