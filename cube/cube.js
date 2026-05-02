module.exports = {
  contextToAppId: ({ securityContext }) => `CUBEJS_APP_${securityContext.tenant_id}`,

  queryRewrite: (query, { securityContext }) => {
    if (!securityContext.tenant_id) {
      throw new Error('tenant_id required in security context');
    }
    const filters = query.filters || [];
    filters.push({
      member: 'EconomicFlow.tenantId',
      operator: 'equals',
      values: [securityContext.tenant_id]
    });
    return { ...query, filters };
  }
};
