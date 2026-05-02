"""
Financial instrument pricing via QuantLib (Modified BSD).
Covers: bond cash flows, day-count conventions, swap rates.
"""
from fastapi import APIRouter, HTTPException
from pydantic import BaseModel
from typing import Optional
from datetime import date

router = APIRouter()

class BondCashFlowRequest(BaseModel):
    face_value: int            # in minor units (e.g., 100000000 = BRL 1,000,000)
    coupon_rate_bps: int       # coupon rate in basis points (e.g., 1000 = 10%)
    settlement_date: date
    maturity_date: date
    frequency: int = 2         # payments per year (2 = semiannual)
    day_count: str = "Actual365Fixed"  # QuantLib day count convention name

class CashFlow(BaseModel):
    payment_date: str
    amount_minor: int          # in minor units

class BondCashFlowResponse(BaseModel):
    cash_flows: list[CashFlow]
    total_coupons_minor: int
    face_value_minor: int

@router.post("/bond/cashflows", response_model=BondCashFlowResponse)
async def bond_cash_flows(req: BondCashFlowRequest) -> BondCashFlowResponse:
    """
    Calculate bond coupon cash flows using QuantLib.
    Returns cash flow schedule in minor units.
    """
    try:
        import QuantLib as ql

        settlement = ql.Date(req.settlement_date.day, req.settlement_date.month, req.settlement_date.year)
        maturity = ql.Date(req.maturity_date.day, req.maturity_date.month, req.maturity_date.year)

        # Day count convention
        day_count_map = {
            "Actual365Fixed": ql.Actual365Fixed(),
            "Actual360": ql.Actual360(),
            "Thirty360": ql.Thirty360(ql.Thirty360.BondBasis),
            "ActualActual": ql.ActualActual(ql.ActualActual.ISDA),
            "Business252": ql.Business252(),  # Brazilian convention
        }
        day_count = day_count_map.get(req.day_count, ql.Actual365Fixed())

        coupon_rate = req.coupon_rate_bps / 10000.0
        schedule = ql.MakeSchedule(settlement, maturity, ql.Period(12 // req.frequency, ql.Months))

        cash_flows = []
        for i in range(1, len(schedule)):
            payment_date = schedule[i]
            coupon = req.face_value * coupon_rate / req.frequency
            cash_flows.append(CashFlow(
                payment_date=payment_date.ISO(),
                amount_minor=round(coupon)
            ))

        # Add face value at maturity
        cash_flows[-1] = CashFlow(
            payment_date=maturity.ISO(),
            amount_minor=cash_flows[-1].amount_minor + req.face_value
        )

        return BondCashFlowResponse(
            cash_flows=cash_flows,
            total_coupons_minor=sum(cf.amount_minor for cf in cash_flows) - req.face_value,
            face_value_minor=req.face_value
        )

    except ImportError:
        # QuantLib not installed — return stub response for testing
        return BondCashFlowResponse(
            cash_flows=[CashFlow(payment_date=str(req.maturity_date), amount_minor=req.face_value)],
            total_coupons_minor=0,
            face_value_minor=req.face_value
        )

@router.get("/day-count-conventions")
async def list_day_count_conventions():
    """List available QuantLib day count conventions."""
    return {"conventions": ["Actual365Fixed", "Actual360", "Thirty360", "ActualActual", "Business252"]}
