#!/usr/bin/env python3
"""Bounded read-only checks of URLs observed in the original build."""
import json
from urllib.error import HTTPError, URLError
from urllib.request import Request, build_opener, HTTPRedirectHandler


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def check(url):
    result = {'url': url, 'method': 'GET'}
    try:
        try:
            response = build_opener(NoRedirect()).open(Request(url), timeout=8)
        except HTTPError as error:
            response = error
        with response:
            result['httpStatus'] = response.code
            raw = response.read(65537)
            result['responseTruncated'] = len(raw) > 65536
            result['contentType'] = response.headers.get('Content-Type')
            if len(raw) <= 65536:
                try:
                    value = json.loads(raw)
                    result['jsonType'] = type(value).__name__
                    if isinstance(value, dict):
                        result['topLevelKeys'] = list(value)[:30]
                except (ValueError, UnicodeError):
                    result['jsonType'] = None
    except (URLError, OSError) as error:
        result['failureCategory'] = type(error).__name__
        result['failureMessage'] = str(getattr(error, 'reason', error))[:400]
    return result


if __name__ == '__main__':
    print(json.dumps({
        'kind': 'GET availability check, not a verified game protocol',
        'results': [check(url) for url in (
            'http://cdn.pavlov-vr.com/version/0.95.30',
            'https://pavlov-ms.vankrupt.com/servers/v1/list',
        )],
    }, indent=2))
