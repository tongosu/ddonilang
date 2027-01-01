export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname === '/api' || url.pathname.startsWith('/api/')) {
      return new Response(null, {status: 404, headers: {'Cache-Control': 'no-store'}});
    }
    if (url.pathname === "/ui/wasm/fixed/ddonirang_tool_bg.ded67658e819d7240bb50b21949784cac703bdd6b50b688a7082fe4909b32175.wasm" && !url.search && ['GET','HEAD'].includes(request.method) &&
        !request.headers.has('Range') && /(?:^|,)\s*br\s*(?:,|$)/i.test(request.headers.get('Accept-Encoding') ?? '')) {
      const path = new URL('/ui/wasm/ddonirang_tool_bg.wasm.br', url);
      const asset = await env.ASSETS.fetch(new Request(path, {method:request.method}));
      if (asset.ok && !/^text\/html/i.test(asset.headers.get('Content-Type') ?? '')) {
        const tag = 'W/"' + url.pathname.split('.').at(-2) + '"';
        const headers = {'Content-Type':'application/wasm','Content-Encoding':'br',
          'Cache-Control':'public, max-age=31536000, immutable','Vary':'Accept-Encoding',
          'ETag':tag,'X-Content-Type-Options':'nosniff'};
        if (request.headers.get('If-None-Match') === tag) {
          await asset.body?.cancel();
          return new Response(null, {status:304, headers});
        }
        return new Response(asset.body,{headers, encodeBody:'manual'});
      }
      await asset.body?.cancel();
    }
    return env.ASSETS.fetch(request);
  }
};
