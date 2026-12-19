      *> Two programs in one deck: MAIN-LEDGER CALLs INTEREST,
      *> passing records BY REFERENCE. Several programs go through
      *> cobol2rust's machine backend, which lays every field out
      *> byte for byte the way GnuCOBOL does.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. MAIN-LEDGER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ACCOUNT.
          05 ACCT-NAME     PIC X(10).
          05 ACCT-BAL      PIC S9(7)V99 COMP-3.
       01 RATE             PIC 9V9999 VALUE 0.0425.
       01 YEARS            PIC 99.
       01 BAL-OUT          PIC $$$,$$$,$$9.99-.
       PROCEDURE DIVISION.
           MOVE "SAVINGS" TO ACCT-NAME
           MOVE 10000.00 TO ACCT-BAL
           DISPLAY "YEAR   BALANCE"
           PERFORM VARYING YEARS FROM 1 BY 1 UNTIL YEARS > 10
               CALL "INTEREST" USING ACCOUNT RATE
               MOVE ACCT-BAL TO BAL-OUT
               DISPLAY "  " YEARS " " BAL-OUT
           END-PERFORM
           STOP RUN.
       END PROGRAM MAIN-LEDGER.

       IDENTIFICATION DIVISION.
       PROGRAM-ID. INTEREST.
       DATA DIVISION.
       LINKAGE SECTION.
       01 L-ACCOUNT.
          05 L-NAME        PIC X(10).
          05 L-BAL         PIC S9(7)V99 COMP-3.
       01 L-RATE           PIC 9V9999.
       PROCEDURE DIVISION USING L-ACCOUNT L-RATE.
           COMPUTE L-BAL ROUNDED = L-BAL * (1 + L-RATE)
           GOBACK.
       END PROGRAM INTEREST.
