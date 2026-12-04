export default {
  fetch(request, env) {
    const from = new URL(request.url);
    const to = new URL(from.pathname + from.search + from.hash, env.CANONICAL_ORIGIN);
    return Response.redirect(to.toString(), 301);
  },
};
