cube(`EconomicFlow`, {
  sql_table: `default.fact_economic_flow_flat`,

  // Business reporting path — uses pre-aggregations
  measures: {
    totalAmount: {
      sql: `CASE WHEN ${CUBE}.leg_direction = 'credit' THEN ${CUBE}.amount_minor ELSE -${CUBE}.amount_minor END`,
      type: `sum`,
      title: 'Net Amount (Minor Units)'
    },
    cashPosition: {
      sql: `CASE WHEN ${CUBE}.leg_direction = 'credit' THEN ${CUBE}.amount_minor ELSE -${CUBE}.amount_minor END`,
      type: `sum`,
      filters: [{
        sql: `${CUBE}._sign = 1 AND ${CUBE}.valid_until = '9999-12-31 00:00:00'`
      }],
      title: 'Cash Position'
    },
    eventCount: { type: `count`, title: 'Event Count' },
    creditAmount: {
      sql: `${CUBE}.amount_minor`,
      type: `sum`,
      filters: [{ sql: `${CUBE}.leg_direction = 'credit'` }]
    },
    debitAmount: {
      sql: `${CUBE}.amount_minor`,
      type: `sum`,
      filters: [{ sql: `${CUBE}.leg_direction = 'debit'` }]
    }
  },

  dimensions: {
    eventId: { sql: `event_id`, type: `string`, primaryKey: true },
    tenantId: { sql: `tenant_id`, type: `string` },
    eventType: { sql: `event_type`, type: `string` },
    currencyCode: { sql: `currency_code`, type: `string` },
    partyId: { sql: `party_id`, type: `string` },
    legDirection: { sql: `leg_direction`, type: `string` },
    eventTime: { sql: `event_time`, type: `time` }
  },

  segments: {
    currentRecords: {
      sql: `${CUBE}._sign = 1 AND ${CUBE}.valid_until = '9999-12-31 00:00:00'`
    }
  },

  preAggregations: {
    dailyCashPosition: {
      measures: [EconomicFlow.cashPosition, EconomicFlow.eventCount],
      dimensions: [EconomicFlow.tenantId, EconomicFlow.currencyCode, EconomicFlow.partyId],
      timeDimension: EconomicFlow.eventTime,
      granularity: `day`,
      partitionGranularity: `month`,
      scheduledRefresh: true,
      buildRangeStart: { sql: `SELECT DATE('2020-01-01')` },
      refreshKey: { every: `1 hour` }
    }
  }
});
