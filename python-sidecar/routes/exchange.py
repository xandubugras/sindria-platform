"""
Exchange data via CCXT (MIT license).
Connects to 100+ centralized exchanges for trading history.
"""
from fastapi import APIRouter, HTTPException, Query
from pydantic import BaseModel
from typing import Optional
import logging

logger = logging.getLogger(__name__)
router = APIRouter()

class TradeRecord(BaseModel):
    id: str
    timestamp: int  # Unix ms
    datetime: str
    symbol: str
    side: str        # 'buy' | 'sell'
    amount: float    # asset amount
    price: float     # price in quote currency
    cost: float      # total in quote currency
    fee_amount: Optional[float] = None
    fee_currency: Optional[str] = None

class TradesResponse(BaseModel):
    exchange: str
    symbol: str
    trades: list[TradeRecord]

@router.get("/exchanges")
async def list_exchanges():
    """List all CCXT-supported exchanges."""
    try:
        import ccxt
        return {"exchanges": list(ccxt.exchanges)[:50], "total": len(ccxt.exchanges)}
    except ImportError:
        return {"exchanges": ["binance", "coinbase", "kraken"], "total": 3, "note": "ccxt not installed"}

@router.get("/{exchange_id}/trades", response_model=TradesResponse)
async def get_trades(
    exchange_id: str,
    symbol: str = Query(..., description="Trading pair, e.g. BTC/USDT"),
    limit: int = Query(100, le=1000)
):
    """Fetch recent trades from a CCXT exchange."""
    try:
        import ccxt
        exchange_class = getattr(ccxt, exchange_id, None)
        if not exchange_class:
            raise HTTPException(status_code=404, detail=f"Exchange {exchange_id} not found")

        exchange = exchange_class({'enableRateLimit': True})
        trades = exchange.fetch_trades(symbol, limit=limit)

        return TradesResponse(
            exchange=exchange_id,
            symbol=symbol,
            trades=[TradeRecord(
                id=str(t['id']),
                timestamp=t['timestamp'],
                datetime=t['datetime'],
                symbol=t['symbol'],
                side=t['side'],
                amount=t['amount'],
                price=t['price'],
                cost=t['cost'],
                fee_amount=t.get('fee', {}).get('cost') if t.get('fee') else None,
                fee_currency=t.get('fee', {}).get('currency') if t.get('fee') else None,
            ) for t in trades]
        )
    except ImportError:
        return TradesResponse(exchange=exchange_id, symbol=symbol, trades=[])
    except Exception as e:
        raise HTTPException(status_code=502, detail=str(e))
